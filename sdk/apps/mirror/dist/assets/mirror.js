const __vite__mapDeps=(i,m=__vite__mapDeps,d=(m.f||(m.f=["./open-office.js?v=cd0d6b32a6b6","./kit.js","./office-kit.js","./meeting-room.js?v=cd0d6b32a6b6","./kitchen-counter.js?v=cd0d6b32a6b6","./hotel-front-desk.js?v=cd0d6b32a6b6","./office-reception.js?v=cd0d6b32a6b6"])))=>i.map(i=>d[i]);
(function(){const e=document.createElement("link").relList;if(e&&e.supports&&e.supports("modulepreload"))return;for(const s of document.querySelectorAll('link[rel="modulepreload"]'))n(s);new MutationObserver(s=>{for(const r of s)if(r.type==="childList")for(const a of r.addedNodes)a.tagName==="LINK"&&a.rel==="modulepreload"&&n(a)}).observe(document,{childList:!0,subtree:!0});function t(s){const r={};return s.integrity&&(r.integrity=s.integrity),s.referrerPolicy&&(r.referrerPolicy=s.referrerPolicy),s.crossOrigin==="use-credentials"?r.credentials="include":s.crossOrigin==="anonymous"?r.credentials="omit":r.credentials="same-origin",r}function n(s){if(s.ep)return;s.ep=!0;const r=t(s);fetch(s.href,r)}})();const Dg=[["CO₂","ppm","co2_ppm"],["PM2.5","µg/m³","pm2_5"],["Temperature","°C","temperature_c","temperature"],["Humidity","%","humidity_pct","humidity"]];function Ng(i){if(!i||typeof i!="object")return[];const e=i;return Dg.flatMap(([t,n,...s])=>{const r=s.map(a=>e[a]).find(Number.isFinite);return typeof r=="number"?[[t,Math.round(r*10)/10+" "+n]]:[]})}function Ig(i){const e=i,n=(Array.isArray(e?.active_names)?e.active_names.filter(s=>typeof s=="string"):[]).join(", ")||e?.name||e?.source;return typeof n=="string"?"Touched · "+n:"Touch detected"}function tc(i){try{return localStorage.getItem("mirror."+i)!=="closed"}catch{return!0}}const os={camera:tc("camera"),mic:tc("mic"),speaker:tc("speaker")};let Pr="simulated";const Kt={get camera(){return Pr==="simulated"||os.camera},get mic(){return Pr==="simulated"||os.mic},get speaker(){return os.speaker}};function ah(i){i!==Pr&&(Pr=i,dl("mic"),dl("camera"))}let vi;function dl(i){vi&&(i==="mic"?Pr==="live"&&Kt.mic?vi.startMic():vi.discardMic():i==="camera"?vi.setCamera(Pr==="live"&&Kt.camera):vi.setSpeaker(Kt.speaker))}function Id(i){if(vi!==i){vi?.discardMic(),vi?.setCamera(!1),vi?.setSpeaker(!1),vi=i;for(const e of["mic","camera","speaker"])dl(e)}}function Fg(i){for(const e of document.querySelectorAll("#devices [data-device]")){const t=e.dataset.device,n=e.getAttribute("aria-label"),s=()=>{e.setAttribute("aria-pressed",String(os[t])),e.title=n+(os[t]?" enabled":" muted")+" in Mirror"};e.onclick=()=>{os[t]=!os[t];try{localStorage.setItem("mirror."+t,os[t]?"open":"closed")}catch{}dl(t),s(),i(t)},s()}}const nc=i=>`${i} s`;function Ug(i,e){const t=`between ${nc(i.from??0)} and ${nc(i.to??i.at??e)}`;if(i.same)return`At the end, ${i.same.join(" and ")} should match.`;if(i.never)return`Nothing on ${i.never.join(" or ")} ${t}.`;const n=Array.isArray(i.topic)?i.topic.join(" or "):i.topic,s=Object.entries(i.is??{}).map(([a,o])=>`${a} ${o}`).join(", ");let r=`Expected ${n}${s?" with "+s:""} ${t}`;if(i.hold&&(r+=`, held until ${nc(i.hold)}`),i.question&&(r+=", ending with a question mark"),i.count){const[a,o]=i.count;r+=a===o?`, exactly ${a} time${a===1?"":"s"}`:`, ${a} to ${o} times`}return i.windows&&(r+=`, in at least ${i.minimum??1} of ${i.windows.length} moments`),r+"."}function Og(i,e,t){const n=new Map;return i.forEach((s,r)=>{const a=e[r]?.status??"pending",o=s.group||s.say,l=n.get(o)??{say:o,status:"met",hint:""};a==="missed"&&l.status!=="missed"?(l.status="missed",l.hint=s.hint||Ug(s,t)):a==="pending"&&l.status==="met"&&(l.status="pending"),n.set(o,l)}),[...n.values()]}const kg=new Set(["walks","sits","stands","looks","types","leans","leaves","waves","drinks","nods","claps","knocks","laughs","yawns","pats"]),Bg=/^(?:screen|sound|air|door|shot|if|event|Clock x1)$|^[\w-]+(?:\/[\w-]+)+(?: |$)/;function zg(i){return Bg.test(i)||i.startsWith("Clock x")?"":i.replace(/^You says?: /,"You: ").replace(/^You (stretch|push)es\b/,"You $1").replace(/^You (\w+)\b/,(e,t)=>kg.has(t)?"You "+t.slice(0,-1):e)}function Fd(i){return i.match(/^.+? says?: (.+)$/)?.[1]}function Gg(i,e){const t=e.filter(a=>a.lang.startsWith("en")),n=t.filter(a=>a.localService),s=n.length?n:t.length?t:e;let r=0;for(const a of i)r=r*31+a.charCodeAt(0)>>>0;return s.length?s[r%s.length]:void 0}function Ud(i){const e=i.filter(t=>t.status==="met").length;return{met:e,total:i.length,all:!!i.length&&e===i.length}}const Od=i=>Math.floor(i/60)+":"+String(Math.floor(i%60)).padStart(2,"0");function Ri(i,e,t=""){const n=document.createElement("button");return n.type="button",n.textContent=i,n.className=t,n.onclick=e,n}function Hg(i){const e=document.createElement("section");e.id="moments",e.hidden=!0,e.setAttribute("aria-label","Moments"),e.innerHTML=`
    <p class="caption" role="status"></p>
    <button class="pill" type="button" aria-expanded="false">▶  Moments</button>
    <div class="player" hidden>
      <article class="card" aria-live="polite">
        <h2></h2>
        <p class="story"></p>
        <p class="lead"></p>
        <ul class="goals"></ul>
        <div class="actions"></div>
        <p class="note"></p>
        <div class="starter" hidden>
          <pre tabindex="0" aria-label="Starter code"><code></code></pre>
          <p class="note" role="status"></p>
        </div>
      </article>
      <fieldset class="bar">
        <div>
          <button class="play" type="button" aria-label="Play">▶</button>
          <select aria-label="Moment"></select>
          <label class="timeline">
            <progress aria-label="Moment progress"></progress>
            <span class="clock"></span>
          </label>
          <span class="room-time" title="Time in the room"></span>
          <select aria-label="Playback speed" title="Start from the beginning at this speed">
            <option value="1">1×</option><option value="2">2×</option><option value="4">4×</option>
          </select>
          <button type="button" aria-label="Restart" title="Restart">↺</button>
          <button type="button" aria-label="Fold moments" title="Fold moments">−</button>
        </div>
        <ul class="live" aria-label="Goals"></ul>
      </fieldset>
    </div>`,document.body.append(e);const t=te=>e.querySelector(te),n=t(".pill"),s=t(".player"),r=t(".card"),a=t(".bar"),[o,l,c]=a.querySelectorAll("button"),[h,u]=a.querySelectorAll("select"),d=t("progress"),f=t(".clock"),m=t(".room-time"),b=t(".live"),g=t(".caption"),p=t(".starter");let x,y,v="",M="",w="",_=!1,S="",L="";const A=new Map;let R="program";const N=new Map;let I,C;const U=()=>x?.moments.find(te=>te.name===v),B=()=>!!y&&y.scene===x?.name&&!!v&&y.moment===v;function H(te){n.hidden=te,n.setAttribute("aria-expanded",String(te)),s.hidden=!te}n.onclick=()=>{H(!0),h.focus()},c.onclick=()=>{H(!1),n.focus()};function J(){return!B()||!y?"before":y.playing?"playing":y.elapsed_s>=y.duration_s&&y.run?"after":"before"}function G(){const te=U(),se=te?.goals??[],le=B()?y.goals:[];return Og(se,le,te?.lasts??y?.duration_s??0)}async function j(){const te=U();if(!te?.starter)return;const se=te.starter.join(`
`)+`
`;p.hidden=!1,p.querySelector("code").textContent=se;const le=p.querySelector(".note");try{await navigator.clipboard.writeText(se),le.textContent=`Copied. Save it as ${te.name.replace(/-/g,"_")}.py, run it, then press Try my program.`}catch{le.textContent="Select the code to copy it. Run it, then press Try my program."}}function Y(){const te=U(),se=y&&N.get(y.run),{met:le,total:De}=Ud(G()),$={moment:v,title:te?.title??v,score:`${le}/${De}`,since:se?.since,until:se?.until??performance.now()},ae=new CustomEvent("mirror:clip",{cancelable:!0,detail:$});window.dispatchEvent(ae)&&pe()?.click()}const pe=()=>document.querySelector("#clip:enabled, #download:enabled");function he(){const te=U(),se=J(),le=G(),{met:De,total:$,all:ae}=Ud(le),oe=B()?A.get(y.run)??"program":R,_e=!!pe()||!!document.querySelector("#clip, #download"),ue=JSON.stringify([v,se,le,oe,_e,x?.name]);if(r.hidden=!te||se==="playing",ue===S||(S=ue,!te))return;r.dataset.phase=se,r.querySelector("h2").textContent=te.title,r.querySelector(".story").textContent=te.story||te.promise||"";const je=r.querySelector(".lead"),Ie=r.querySelector(".goals"),Ze=r.querySelector(".actions"),tt=r.querySelector(".note"),lt=!!te.example;if(se==="after"){je.textContent=(oe==="example"?"The example: ":"")+`${De} of ${$} ✓`+(ae?" Nice!":""),Ie.replaceChildren(...le.map(mt=>{const Je=document.createElement("li");if(Je.dataset.status=mt.status,Je.textContent=(mt.status==="met"?"✓ ":"○ ")+mt.say,mt.status!=="met"&&mt.hint){const gt=document.createElement("small");gt.textContent=mt.hint,Je.append(gt)}return Je}));const O=oe==="example"?[Ri("▶ Try my program",()=>me("program"),"primary"),Ri("↺ Watch again",()=>me("example"))]:[Ri("↺ Try again",()=>me("program"),"primary"),...lt&&!ae?[Ri("▶ Watch the example",()=>me("example"))]:[]];_e&&O.push(Ri("🎬 Clip",Y)),te.starter&&(oe==="example"||!ae)&&O.push(Ri("</> Starter code",()=>void j())),Ze.replaceChildren(...O),tt.textContent=oe==="example"?"Now run your own program and try it.":""}else je.textContent=le.length?"Your robot should:":"",Ie.replaceChildren(...le.map(O=>{const mt=document.createElement("li");return mt.textContent=O.say,mt})),Ze.replaceChildren(...lt?[Ri("▶ Watch the example",()=>me("example"))]:[],Ri("▶ Try my program",()=>me("program"),"primary"),...te.starter?[Ri("</> Starter code",()=>void j())]:[]),tt.textContent="Start your program first, so it is listening when the moment begins."}function V(){const te=J()==="playing"?G():[],se=JSON.stringify(te.map(le=>le.status==="met"));se!==L&&(L=se,b.replaceChildren(...te.map(le=>{const De=document.createElement("li"),$=le.status==="met";return De.dataset.status=$?"met":"open",De.textContent=($?"✓ ":"○ ")+le.say,De.ariaLabel=le.say+($?", done":", not yet"),De})))}function ce(){if(e.hidden=!x?.moments.length||!y||y.scene!==x.name,e.hidden)return;v&&!U()&&(v=""),h.value!==v&&(h.value=v);const te=J(),se=B()?y:void 0,le=se?.playing&&!se.paused;o.textContent=le?"Ⅱ":"▶",o.ariaLabel=o.title=le?"Pause":se?.paused?"Resume":v?"Try my program":"Play",l.disabled=!se;const De=se?.duration_s??U()?.lasts??0,$=se?.elapsed_s??0;d.max=De||1,d.value=$,f.textContent=Od($)+" / "+Od(De),m.hidden=te!=="playing",s.dataset.phase=te;const ae=te==="playing"&&A.get(se.run)==="example"?"Example · ":"",oe=M||(te==="playing"?ae+w:"");g.textContent!==oe&&(g.textContent=oe),g.classList.toggle("heard",_&&!M&&te==="playing"),he(),V()}function Me(){C&&window.speechSynthesis.cancel(),C=void 0}function Re(te){const se=y?.run!==te.run||y?.scene!==te.scene,le=se||y?.step!==te.step,De=y;if(y=te,se&&(Me(),M="",p.hidden=!0,te.moment&&(v=te.moment,H(!0)),w=U()?.story??"",_=!1,te.playing&&N.set(te.run,{since:performance.now()})),De?.playing&&!te.playing&&!se){const ue=N.get(te.run);ue&&(ue.until=performance.now())}if(le&&te.caption){const ue=zg(te.caption);ue&&(w=ue,_=!!Fd(te.caption))}if(te.moment&&u.value!==String(te.speed)){if(u.querySelector("[data-external]")?.remove(),![1,2,4].includes(te.speed)){const ue=new Option(te.speed+"×",String(te.speed));ue.dataset.external="",u.add(ue)}u.value=String(te.speed)}if(ce(),!Kt.speaker||e.hidden||!B()||!te.playing||te.paused)return Me();if(!le||!te.people?.some(ue=>ue.speaking)||!window.speechSynthesis)return;const $=Fd(te.caption??"");if(!$)return;Me();const ae=new SpeechSynthesisUtterance($),oe=te.people.find(ue=>ue.speaking),_e=Gg(oe?.id??oe?.name??"you",window.speechSynthesis.getVoices());_e&&(ae.voice=_e,ae.lang=_e.lang),ae.rate=Math.min(2,te.speed),ae.onend=ae.onerror=()=>{C===ae&&(C=void 0)},C=ae,window.speechSynthesis.speak(ae)}async function de(te){if(a.disabled)return;const se=I;a.disabled=!0,r.inert=!0,M="";try{const le=await i.call("sim/play",te);typeof le?.run=="number"&&"moment"in te&&A.set(le.run,te.example?"example":"program")}catch(le){se===I&&(M=le instanceof Error?le.message:String(le))}finally{se===I&&(a.disabled=!1,r.inert=!1,S="",ce())}}function me(te=R){const se=v||x?.moments[0]?.name;if(!se)return;v=se,R=te;const le={moment:se,speed:Number(u.value)||1};te==="example"&&(le.example=!0),de(le)}return h.onchange=()=>{v=h.value,p.hidden=!0,R="program",(!v||y?.playing)&&de({stop:!0}),v||H(!1),S="",ce()},o.onclick=()=>B()&&y?.playing?void de({pause:!y.paused}):me(),l.onclick=()=>me(B()?A.get(y.run)??"program":R),u.onchange=()=>{B()&&y?.playing&&me(A.get(y.run)??"program")},(te=!1)=>{te&&y?.moment&&i.state.phase==="open"&&i.call("sim/play",{stop:!0}).catch(()=>{});const se=!te&&[...i.services.values()].some(ae=>ae.name==="sim/play");if(se===!!I)return;if(!se){I?.(),I=void 0,Me(),y=x=void 0,a.disabled=!1,r.inert=!1,e.hidden=!0;return}const le=i.subscribe("sim/scene",ae=>{const oe=ae;x=typeof oe?.name=="string"&&Array.isArray(oe.moments)?oe:void 0,h.replaceChildren(new Option("None: just the room",""),...(x?.moments??[]).map(_e=>new Option(_e.title,_e.name))),S="",ce()}),De=i.subscribe("sim/stage",ae=>{const oe=ae;typeof oe?.scene=="string"&&Array.isArray(oe.goals)&&Re(oe)}),$=i.subscribe("sim/clock",ae=>{const{time:oe,rate:_e}=ae;if(typeof oe!="string")return;const ue=typeof _e=="number"&&y?.speed?Math.round(_e/y.speed):1;m.textContent=oe.replace(/^0/,"")+(ue>1?` ⏩ ×${ue}`:"")});I=()=>{le(),De(),$()}}}const ic=new Map;function hm(i,e="high"){let t=ic.get(i);return t||(t=fetch(i,{priority:e}).then(n=>{if(!n.ok)throw new Error("Room file unavailable: "+i);return n.arrayBuffer()}).catch(n=>{throw ic.delete(i),n}),ic.set(i,t)),t}const Vg="modulepreload",Wg=function(i,e){return new URL(i,e).href},kd={},ur=function(e,t,n){let s=Promise.resolve();if(t&&t.length>0){let a=function(h){return Promise.all(h.map(u=>Promise.resolve(u).then(d=>({status:"fulfilled",value:d}),d=>({status:"rejected",reason:d}))))};const o=document.getElementsByTagName("link"),l=document.querySelector("meta[property=csp-nonce]"),c=l?.nonce||l?.getAttribute("nonce");s=a(t.map(h=>{if(h=Wg(h,n),h in kd)return;kd[h]=!0;const u=h.endsWith(".css"),d=u?'[rel="stylesheet"]':"";if(!!n)for(let b=o.length-1;b>=0;b--){const g=o[b];if(g.href===h&&(!u||g.rel==="stylesheet"))return}else if(document.querySelector(`link[href="${h}"]${d}`))return;const m=document.createElement("link");if(m.rel=u?"stylesheet":Vg,u||(m.as="script"),m.crossOrigin="",m.href=h,c&&m.setAttribute("nonce",c),document.head.appendChild(m),u)return new Promise((b,g)=>{m.addEventListener("load",b),m.addEventListener("error",()=>g(new Error(`Unable to preload CSS for ${h}`)))})}))}function r(a){const o=new Event("vite:preloadError",{cancelable:!0});if(o.payload=a,window.dispatchEvent(o),!o.defaultPrevented)throw a}return s.then(a=>{for(const o of a||[])o.status==="rejected"&&r(o.reason);return e().catch(r)})},Xi="home-office-morning",xu=[{id:Xi,label:"Home office · Morning",picture:"morning.jpg",order:0},{id:"open-office",label:"Office · Team desk",picture:"rooms/open-office.jpg",order:10,load:()=>ur(()=>import("./open-office.js?v=cd0d6b32a6b6"),__vite__mapDeps([0,1,2]),import.meta.url)},{id:"meeting-room",label:"Meeting room",picture:"rooms/meeting-room.jpg",order:11,load:()=>ur(()=>import("./meeting-room.js?v=cd0d6b32a6b6"),__vite__mapDeps([3,1,2]),import.meta.url)},{id:"kitchen-counter",label:"Kitchen counter",picture:"rooms/kitchen-counter.jpg",order:12,load:()=>ur(()=>import("./kitchen-counter.js?v=cd0d6b32a6b6"),__vite__mapDeps([4,1,2]),import.meta.url)},{id:"hotel-front-desk",label:"Hotel front desk",picture:"rooms/hotel-front-desk.jpg",order:40,load:()=>ur(()=>import("./hotel-front-desk.js?v=cd0d6b32a6b6"),__vite__mapDeps([5,1]),import.meta.url)},{id:"office-reception",label:"Office reception",picture:"rooms/office-reception.jpg",order:50,load:()=>ur(()=>import("./office-reception.js?v=cd0d6b32a6b6"),__vite__mapDeps([6,1]),import.meta.url)}].sort((i,e)=>i.order-e.order),xr=i=>xu.find(e=>e.id===i);async function yu(i,e,t=!1){if(!i.load)return;let n=0;const s=i.procedural?["hdr"]:["glb","hdr"],r=()=>e(Math.round(++n*60/(s.length+1))),a=i.load().then(c=>(r(),c)),o=t?"low":"high",l=s.map(c=>hm("rooms/"+i.id+"."+c,o).then(r));return await Promise.all([a,...l]),a}function qg(i){const e=xr(i);e?.load&&yu(e,()=>{},!0).catch(()=>{})}function Xg(){if(navigator.connection?.saveData)return;const i=xu.filter(t=>t.load);function e(){const t=i.shift();if(!t)return;const n=()=>void yu(t,()=>{},!0).catch(()=>{}).then(e);window.requestIdleCallback?window.requestIdleCallback(n):setTimeout(n,400)}e()}function jg(i){const e=document.getElementById("room-loading"),t=e.querySelector("progress"),n=e.querySelector("span");e.querySelector("img").src=i.picture,e.classList.add("visible"),t.hidden=!1,e.dataset.room=i.id;function s(r){e.dataset.room===i.id&&(n.textContent="Loading "+i.label+"… "+r+"%",t.value=r)}return s(0),s}function sc(i=!1){const e=document.getElementById("room-loading");delete e.dataset.room,i?(e.querySelector("span").textContent="Room unavailable. Choose another room or try again.",e.querySelector("progress").hidden=!0,setTimeout(()=>{e.dataset.room||e.classList.remove("visible")},3500)):e.classList.remove("visible")}function Kg(i,e,t){const n=t.querySelector("form"),s=n.querySelector("#home-room"),r=n.querySelector("#live-room");s&&(s.dataset.room=Xi),r&&(r.dataset.room="live");const a=r??n.querySelector(".soon");for(const m of xu){if(!m.load)continue;const b=document.createElement("button");b.className="place",b.dataset.room=m.id;const g=document.createElement("img");g.src=m.picture,g.alt="",g.decoding="async",b.append(g,m.label),n.insertBefore(b,a)}for(const m of n.querySelectorAll(".place")){const b=m.dataset.room;!b||b==="live"||(m.onpointerenter=m.onfocus=()=>qg(b),m.onclick=g=>{d=void 0,h(b),xr(b)?.load&&(g.preventDefault(),m.classList.add("picking"),requestAnimationFrame(()=>requestAnimationFrame(()=>{m.classList.remove("picking"),t.open&&t.close()})))})}const o=()=>[...i.services.values()].some(m=>m.name==="sim/scene");let l,c;function h(m){e(m),o()&&(c=m,l||u())}async function u(){for(;c;){l=c,c=void 0;try{await i.call("sim/scene",{scene:l})}catch(m){console.warn(`The simulator has no room ${l}; showing it in Mirror only`,m)}finally{l=void 0}}}let d=xr(new URLSearchParams(location.search).get("room"))?.id;d&&e(d);let f=Xi;i.subscribe("sim/scene",m=>{const b=m?.name;if(typeof b=="string"){if(d&&b!==d){h(d),d=void 0;return}d=void 0,b!==l&&b!==f&&xr(b)&&e(b),f=b}}),window.addEventListener("mirror:room-error",m=>{const b=m.detail;d=void 0,h(b==="live"?Xi:b)}),window.addEventListener("mirror:place",m=>{const b=m.detail?.id;for(const g of n.querySelectorAll(".place"))g.setAttribute("aria-current",String(g.dataset.room===b))})}var Su=(i,e,t)=>{if(!e.has(i))throw TypeError("Cannot "+t)},z=(i,e,t)=>(Su(i,e,"read from private field"),t?t.call(i):e.get(i)),ot=(i,e,t)=>{if(e.has(i))throw TypeError("Cannot add the same private member more than once");e instanceof WeakSet?e.add(i):e.set(i,t)},sn=(i,e,t,n)=>(Su(i,e,"write to private field"),e.set(i,t),t),$g=(i,e,t,n)=>({set _(s){sn(i,e,s)},get _(){return z(i,e,n)}}),pt=(i,e,t)=>(Su(i,e,"access private method"),t),bt=new Uint8Array(8),Mi=new DataView(bt.buffer),jt=i=>[(i%256+256)%256],Mt=i=>(Mi.setUint16(0,i,!1),[bt[0],bt[1]]),Yg=i=>(Mi.setInt16(0,i,!1),[bt[0],bt[1]]),um=i=>(Mi.setUint32(0,i,!1),[bt[1],bt[2],bt[3]]),Ne=i=>(Mi.setUint32(0,i,!1),[bt[0],bt[1],bt[2],bt[3]]),Jg=i=>(Mi.setInt32(0,i,!1),[bt[0],bt[1],bt[2],bt[3]]),Fs=i=>(Mi.setUint32(0,Math.floor(i/2**32),!1),Mi.setUint32(4,i,!1),[bt[0],bt[1],bt[2],bt[3],bt[4],bt[5],bt[6],bt[7]]),Mu=i=>(Mi.setInt16(0,2**8*i,!1),[bt[0],bt[1]]),gi=i=>(Mi.setInt32(0,2**16*i,!1),[bt[0],bt[1],bt[2],bt[3]]),rc=i=>(Mi.setInt32(0,2**30*i,!1),[bt[0],bt[1],bt[2],bt[3]]),Vn=(i,e=!1)=>{let t=Array(i.length).fill(null).map((n,s)=>i.charCodeAt(s));return e&&t.push(0),t},fl=i=>i&&i[i.length-1],wu=i=>{let e;for(let t of i)(!e||t.presentationTimestamp>e.presentationTimestamp)&&(e=t);return e},yi=(i,e,t=!0)=>{let n=i*e;return t?Math.round(n):n},dm=i=>{let e=i*(Math.PI/180),t=Math.cos(e),n=Math.sin(e);return[t,n,0,-n,t,0,0,0,1]},fm=dm(0),pm=i=>[gi(i[0]),gi(i[1]),rc(i[2]),gi(i[3]),gi(i[4]),rc(i[5]),gi(i[6]),gi(i[7]),rc(i[8])],va=i=>!i||typeof i!="object"?i:Array.isArray(i)?i.map(va):Object.fromEntries(Object.entries(i).map(([e,t])=>[e,va(t)])),Lr=i=>i>=0&&i<2**32,qt=(i,e,t)=>({type:i,contents:e&&new Uint8Array(e.flat(10)),children:t}),Dt=(i,e,t,n,s)=>qt(i,[jt(e),um(t),n??[]],s),Zg=i=>{let e=512;return i.fragmented?qt("ftyp",[Vn("iso5"),Ne(e),Vn("iso5"),Vn("iso6"),Vn("mp41")]):qt("ftyp",[Vn("isom"),Ne(e),Vn("isom"),i.holdsAvc?Vn("avc1"):[],Vn("mp41")])},oh=i=>({type:"mdat",largeSize:i}),Qg=i=>({type:"free",size:i}),Qo=(i,e,t=!1)=>qt("moov",null,[e1(e,i),...i.map(n=>t1(n,e)),t?D1(i):null]),e1=(i,e)=>{let t=yi(Math.max(0,...e.filter(a=>a.samples.length>0).map(a=>{const o=wu(a.samples);return o.presentationTimestamp+o.duration})),hh),n=Math.max(...e.map(a=>a.id))+1,s=!Lr(i)||!Lr(t),r=s?Fs:Ne;return Dt("mvhd",+s,0,[r(i),r(i),Ne(hh),r(t),gi(1),Mu(1),Array(10).fill(0),pm(fm),Array(24).fill(0),Ne(n)])},t1=(i,e)=>qt("trak",null,[n1(i,e),i1(i,e)]),n1=(i,e)=>{let t=wu(i.samples),n=yi(t?t.presentationTimestamp+t.duration:0,hh),s=!Lr(e)||!Lr(n),r=s?Fs:Ne,a;return i.info.type==="video"?a=typeof i.info.rotation=="number"?dm(i.info.rotation):i.info.rotation:a=fm,Dt("tkhd",+s,3,[r(e),r(e),Ne(i.id),Ne(0),r(n),Array(8).fill(0),Mt(0),Mt(0),Mu(i.info.type==="audio"?1:0),Mt(0),pm(a),gi(i.info.type==="video"?i.info.width:0),gi(i.info.type==="video"?i.info.height:0)])},i1=(i,e)=>qt("mdia",null,[s1(i,e),r1(i.info.type==="video"?"vide":"soun"),a1(i)]),s1=(i,e)=>{let t=wu(i.samples),n=yi(t?t.presentationTimestamp+t.duration:0,i.timescale),s=!Lr(e)||!Lr(n),r=s?Fs:Ne;return Dt("mdhd",+s,0,[r(e),r(e),Ne(i.timescale),r(n),Mt(21956),Mt(0)])},r1=i=>Dt("hdlr",0,0,[Vn("mhlr"),Vn(i),Ne(0),Ne(0),Ne(0),Vn("mp4-muxer-hdlr",!0)]),a1=i=>qt("minf",null,[i.info.type==="video"?o1():l1(),c1(),d1(i)]),o1=()=>Dt("vmhd",0,1,[Mt(0),Mt(0),Mt(0),Mt(0)]),l1=()=>Dt("smhd",0,0,[Mt(0),Mt(0)]),c1=()=>qt("dinf",null,[h1()]),h1=()=>Dt("dref",0,0,[Ne(1)],[u1()]),u1=()=>Dt("url ",0,1),d1=i=>{const e=i.compositionTimeOffsetTable.length>1||i.compositionTimeOffsetTable.some(t=>t.sampleCompositionTimeOffset!==0);return qt("stbl",null,[f1(i),E1(i),A1(i),R1(i),C1(i),P1(i),e?L1(i):null])},f1=i=>Dt("stsd",0,0,[Ne(1)],[i.info.type==="video"?p1(H1[i.info.codec],i):M1(W1[i.info.codec],i)]),p1=(i,e)=>qt(i,[Array(6).fill(0),Mt(1),Mt(0),Mt(0),Array(12).fill(0),Mt(e.info.width),Mt(e.info.height),Ne(4718592),Ne(4718592),Ne(0),Mt(1),Array(32).fill(0),Mt(24),Yg(65535)],[V1[e.info.codec](e),e.info.decoderConfig.colorSpace?v1(e):null]),m1={bt709:1,bt470bg:5,smpte170m:6},g1={bt709:1,smpte170m:6,"iec61966-2-1":13},b1={rgb:0,bt709:1,bt470bg:5,smpte170m:6},v1=i=>qt("colr",[Vn("nclx"),Mt(m1[i.info.decoderConfig.colorSpace.primaries]),Mt(g1[i.info.decoderConfig.colorSpace.transfer]),Mt(b1[i.info.decoderConfig.colorSpace.matrix]),jt((i.info.decoderConfig.colorSpace.fullRange?1:0)<<7)]),_1=i=>i.info.decoderConfig&&qt("avcC",[...new Uint8Array(i.info.decoderConfig.description)]),x1=i=>i.info.decoderConfig&&qt("hvcC",[...new Uint8Array(i.info.decoderConfig.description)]),y1=i=>{if(!i.info.decoderConfig)return null;let e=i.info.decoderConfig;if(!e.colorSpace)throw new Error("'colorSpace' is required in the decoder config for VP9.");let t=e.codec.split("."),n=Number(t[1]),s=Number(t[2]),o=(Number(t[3])<<4)+(0<<1)+Number(e.colorSpace.fullRange);return Dt("vpcC",1,0,[jt(n),jt(s),jt(o),jt(2),jt(2),jt(2),Mt(0)])},S1=()=>{let t=(1<<7)+1;return qt("av1C",[t,0,0,0])},M1=(i,e)=>qt(i,[Array(6).fill(0),Mt(1),Mt(0),Mt(0),Ne(0),Mt(e.info.numberOfChannels),Mt(16),Mt(0),Mt(0),gi(e.info.sampleRate)],[q1[e.info.codec](e)]),w1=i=>{let e=new Uint8Array(i.info.decoderConfig.description);return Dt("esds",0,0,[Ne(58753152),jt(32+e.byteLength),Mt(1),jt(0),Ne(75530368),jt(18+e.byteLength),jt(64),jt(21),um(0),Ne(130071),Ne(130071),Ne(92307584),jt(e.byteLength),...e,Ne(109084800),jt(1),jt(2)])},T1=i=>{let e=3840,t=0;const n=i.info.decoderConfig?.description;if(n){if(n.byteLength<18)throw new TypeError("Invalid decoder description provided for Opus; must be at least 18 bytes long.");const s=ArrayBuffer.isView(n)?new DataView(n.buffer,n.byteOffset,n.byteLength):new DataView(n);e=s.getUint16(10,!0),t=s.getInt16(14,!0)}return qt("dOps",[jt(0),jt(i.info.numberOfChannels),Mt(e),Ne(i.info.sampleRate),Mu(t),jt(0)])},E1=i=>Dt("stts",0,0,[Ne(i.timeToSampleTable.length),i.timeToSampleTable.map(e=>[Ne(e.sampleCount),Ne(e.sampleDelta)])]),A1=i=>{if(i.samples.every(t=>t.type==="key"))return null;let e=[...i.samples.entries()].filter(([,t])=>t.type==="key");return Dt("stss",0,0,[Ne(e.length),e.map(([t])=>Ne(t+1))])},R1=i=>Dt("stsc",0,0,[Ne(i.compactlyCodedChunkTable.length),i.compactlyCodedChunkTable.map(e=>[Ne(e.firstChunk),Ne(e.samplesPerChunk),Ne(1)])]),C1=i=>Dt("stsz",0,0,[Ne(0),Ne(i.samples.length),i.samples.map(e=>Ne(e.size))]),P1=i=>i.finalizedChunks.length>0&&fl(i.finalizedChunks).offset>=2**32?Dt("co64",0,0,[Ne(i.finalizedChunks.length),i.finalizedChunks.map(e=>Fs(e.offset))]):Dt("stco",0,0,[Ne(i.finalizedChunks.length),i.finalizedChunks.map(e=>Ne(e.offset))]),L1=i=>Dt("ctts",0,0,[Ne(i.compositionTimeOffsetTable.length),i.compositionTimeOffsetTable.map(e=>[Ne(e.sampleCount),Ne(e.sampleCompositionTimeOffset)])]),D1=i=>qt("mvex",null,i.map(N1)),N1=i=>Dt("trex",0,0,[Ne(i.id),Ne(1),Ne(0),Ne(0),Ne(0)]),Bd=(i,e)=>qt("moof",null,[I1(i),...e.map(F1)]),I1=i=>Dt("mfhd",0,0,[Ne(i)]),mm=i=>{let e=0,t=0,n=0,s=0,r=i.type==="delta";return t|=+r,r?e|=1:e|=2,e<<24|t<<16|n<<8|s},F1=i=>qt("traf",null,[U1(i),O1(i),k1(i)]),U1=i=>{let e=0;e|=8,e|=16,e|=32,e|=131072;let t=i.currentChunk.samples[1]??i.currentChunk.samples[0],n={duration:t.timescaleUnitsToNextSample,size:t.size,flags:mm(t)};return Dt("tfhd",0,e,[Ne(i.id),Ne(n.duration),Ne(n.size),Ne(n.flags)])},O1=i=>Dt("tfdt",1,0,[Fs(yi(i.currentChunk.startTimestamp,i.timescale))]),k1=i=>{let e=i.currentChunk.samples.map(b=>b.timescaleUnitsToNextSample),t=i.currentChunk.samples.map(b=>b.size),n=i.currentChunk.samples.map(mm),s=i.currentChunk.samples.map(b=>yi(b.presentationTimestamp-b.decodeTimestamp,i.timescale)),r=new Set(e),a=new Set(t),o=new Set(n),l=new Set(s),c=o.size===2&&n[0]!==n[1],h=r.size>1,u=a.size>1,d=!c&&o.size>1,f=l.size>1||[...l].some(b=>b!==0),m=0;return m|=1,m|=4*+c,m|=256*+h,m|=512*+u,m|=1024*+d,m|=2048*+f,Dt("trun",1,m,[Ne(i.currentChunk.samples.length),Ne(i.currentChunk.offset-i.currentChunk.moofOffset||0),c?Ne(n[0]):[],i.currentChunk.samples.map((b,g)=>[h?Ne(e[g]):[],u?Ne(t[g]):[],d?Ne(n[g]):[],f?Jg(s[g]):[]])])},B1=i=>qt("mfra",null,[...i.map(z1),G1()]),z1=(i,e)=>Dt("tfra",1,0,[Ne(i.id),Ne(63),Ne(i.finalizedChunks.length),i.finalizedChunks.map(n=>[Fs(yi(n.startTimestamp,i.timescale)),Fs(n.moofOffset),Ne(e+1),Ne(1),Ne(1)])]),G1=()=>Dt("mfro",0,0,[Ne(0)]),H1={avc:"avc1",hevc:"hvc1",vp9:"vp09",av1:"av01"},V1={avc:_1,hevc:x1,vp9:y1,av1:S1},W1={aac:"mp4a",opus:"Opus"},q1={aac:w1,opus:T1},Gl=class{},gm=class extends Gl{constructor(){super(...arguments),this.buffer=null}},bm=class extends Gl{constructor(i){if(super(),this.options=i,typeof i!="object")throw new TypeError("StreamTarget requires an options object to be passed to its constructor.");if(i.onData){if(typeof i.onData!="function")throw new TypeError("options.onData, when provided, must be a function.");if(i.onData.length<2)throw new TypeError("options.onData, when provided, must be a function that takes in at least two arguments (data and position). Ignoring the position argument, which specifies the byte offset at which the data is to be written, can lead to broken outputs.")}if(i.chunked!==void 0&&typeof i.chunked!="boolean")throw new TypeError("options.chunked, when provided, must be a boolean.");if(i.chunkSize!==void 0&&(!Number.isInteger(i.chunkSize)||i.chunkSize<1024))throw new TypeError("options.chunkSize, when provided, must be an integer and not smaller than 1024.")}},X1=class extends Gl{constructor(i,e){if(super(),this.stream=i,this.options=e,!(i instanceof FileSystemWritableFileStream))throw new TypeError("FileSystemWritableFileStreamTarget requires a FileSystemWritableFileStream instance.");if(e!==void 0&&typeof e!="object")throw new TypeError("FileSystemWritableFileStreamTarget's options, when provided, must be an object.");if(e&&e.chunkSize!==void 0&&(!Number.isInteger(e.chunkSize)||e.chunkSize<=0))throw new TypeError("options.chunkSize, when provided, must be a positive integer")}},ws,dr,vm=class{constructor(){this.pos=0,ot(this,ws,new Uint8Array(8)),ot(this,dr,new DataView(z(this,ws).buffer)),this.offsets=new WeakMap}seek(i){this.pos=i}writeU32(i){z(this,dr).setUint32(0,i,!1),this.write(z(this,ws).subarray(0,4))}writeU64(i){z(this,dr).setUint32(0,Math.floor(i/2**32),!1),z(this,dr).setUint32(4,i,!1),this.write(z(this,ws).subarray(0,8))}writeAscii(i){for(let e=0;e<i.length;e++)z(this,dr).setUint8(e%8,i.charCodeAt(e)),e%8===7&&this.write(z(this,ws));i.length%8!==0&&this.write(z(this,ws).subarray(0,i.length%8))}writeBox(i){if(this.offsets.set(i,this.pos),i.contents&&!i.children)this.writeBoxHeader(i,i.size??i.contents.byteLength+8),this.write(i.contents);else{let e=this.pos;if(this.writeBoxHeader(i,0),i.contents&&this.write(i.contents),i.children)for(let s of i.children)s&&this.writeBox(s);let t=this.pos,n=i.size??t-e;this.seek(e),this.writeBoxHeader(i,n),this.seek(t)}}writeBoxHeader(i,e){this.writeU32(i.largeSize?1:e),this.writeAscii(i.type),i.largeSize&&this.writeU64(e)}measureBoxHeader(i){return 8+(i.largeSize?8:0)}patchBox(i){let e=this.pos;this.seek(this.offsets.get(i)),this.writeBox(i),this.seek(e)}measureBox(i){if(i.contents&&!i.children)return this.measureBoxHeader(i)+i.contents.byteLength;{let e=this.measureBoxHeader(i);if(i.contents&&(e+=i.contents.byteLength),i.children)for(let t of i.children)t&&(e+=this.measureBox(t));return e}}};ws=new WeakMap;dr=new WeakMap;var el,Ls,Na,ca,tl,lh,j1=class extends vm{constructor(i){super(),ot(this,tl),ot(this,el,void 0),ot(this,Ls,new ArrayBuffer(2**16)),ot(this,Na,new Uint8Array(z(this,Ls))),ot(this,ca,0),sn(this,el,i)}write(i){pt(this,tl,lh).call(this,this.pos+i.byteLength),z(this,Na).set(i,this.pos),this.pos+=i.byteLength,sn(this,ca,Math.max(z(this,ca),this.pos))}finalize(){pt(this,tl,lh).call(this,this.pos),z(this,el).buffer=z(this,Ls).slice(0,Math.max(z(this,ca),this.pos))}};el=new WeakMap;Ls=new WeakMap;Na=new WeakMap;ca=new WeakMap;tl=new WeakSet;lh=function(i){let e=z(this,Ls).byteLength;for(;e<i;)e*=2;if(e===z(this,Ls).byteLength)return;let t=new ArrayBuffer(e),n=new Uint8Array(t);n.set(z(this,Na),0),sn(this,Ls,t),sn(this,Na,n)};var K1=2**24,$1=2,_a,Ts,ha,ji,Fn,pl,ch,Tu,_m,Eu,xm,xa,ml,Au=class extends vm{constructor(i){super(),ot(this,pl),ot(this,Tu),ot(this,Eu),ot(this,xa),ot(this,_a,void 0),ot(this,Ts,[]),ot(this,ha,void 0),ot(this,ji,void 0),ot(this,Fn,[]),sn(this,_a,i),sn(this,ha,i.options?.chunked??!1),sn(this,ji,i.options?.chunkSize??K1)}write(i){z(this,Ts).push({data:i.slice(),start:this.pos}),this.pos+=i.byteLength}flush(){if(z(this,Ts).length===0)return;let i=[],e=[...z(this,Ts)].sort((t,n)=>t.start-n.start);i.push({start:e[0].start,size:e[0].data.byteLength});for(let t=1;t<e.length;t++){let n=i[i.length-1],s=e[t];s.start<=n.start+n.size?n.size=Math.max(n.size,s.start+s.data.byteLength-n.start):i.push({start:s.start,size:s.data.byteLength})}for(let t of i){t.data=new Uint8Array(t.size);for(let n of z(this,Ts))t.start<=n.start&&n.start<t.start+t.size&&t.data.set(n.data,n.start-t.start);z(this,ha)?(pt(this,pl,ch).call(this,t.data,t.start),pt(this,xa,ml).call(this)):z(this,_a).options.onData?.(t.data,t.start)}z(this,Ts).length=0}finalize(){z(this,ha)&&pt(this,xa,ml).call(this,!0)}};_a=new WeakMap;Ts=new WeakMap;ha=new WeakMap;ji=new WeakMap;Fn=new WeakMap;pl=new WeakSet;ch=function(i,e){let t=z(this,Fn).findIndex(o=>o.start<=e&&e<o.start+z(this,ji));t===-1&&(t=pt(this,Eu,xm).call(this,e));let n=z(this,Fn)[t],s=e-n.start,r=i.subarray(0,Math.min(z(this,ji)-s,i.byteLength));n.data.set(r,s);let a={start:s,end:s+r.byteLength};if(pt(this,Tu,_m).call(this,n,a),n.written[0].start===0&&n.written[0].end===z(this,ji)&&(n.shouldFlush=!0),z(this,Fn).length>$1){for(let o=0;o<z(this,Fn).length-1;o++)z(this,Fn)[o].shouldFlush=!0;pt(this,xa,ml).call(this)}r.byteLength<i.byteLength&&pt(this,pl,ch).call(this,i.subarray(r.byteLength),e+r.byteLength)};Tu=new WeakSet;_m=function(i,e){let t=0,n=i.written.length-1,s=-1;for(;t<=n;){let r=Math.floor(t+(n-t+1)/2);i.written[r].start<=e.start?(t=r+1,s=r):n=r-1}for(i.written.splice(s+1,0,e),(s===-1||i.written[s].end<e.start)&&s++;s<i.written.length-1&&i.written[s].end>=i.written[s+1].start;)i.written[s].end=Math.max(i.written[s].end,i.written[s+1].end),i.written.splice(s+1,1)};Eu=new WeakSet;xm=function(i){let t={start:Math.floor(i/z(this,ji))*z(this,ji),data:new Uint8Array(z(this,ji)),written:[],shouldFlush:!1};return z(this,Fn).push(t),z(this,Fn).sort((n,s)=>n.start-s.start),z(this,Fn).indexOf(t)};xa=new WeakSet;ml=function(i=!1){for(let e=0;e<z(this,Fn).length;e++){let t=z(this,Fn)[e];if(!(!t.shouldFlush&&!i)){for(let n of t.written)z(this,_a).options.onData?.(t.data.subarray(n.start,n.end),t.start+n.start);z(this,Fn).splice(e--,1)}}};var Y1=class extends Au{constructor(i){super(new bm({onData:(e,t)=>i.stream.write({type:"write",data:e,position:t}),chunked:!0,chunkSize:i.options?.chunkSize}))}},hh=1e3,J1=["avc","hevc","vp9","av1"],Z1=["aac","opus"],Q1=2082844800,eb=["strict","offset","cross-track-offset"],We,$e,gl,Dn,on,tn,gr,yr,Ru,Es,As,ya,uh,ym,dh,Sm,Cu,Mm,fh,wm,Pu,Tm,nl,ph,fi,ki,Lu,Em,Sa,bl,vl,Du,Dr,so,il,mh,tb=class{constructor(i){if(ot(this,uh),ot(this,dh),ot(this,Cu),ot(this,fh),ot(this,Pu),ot(this,nl),ot(this,fi),ot(this,Lu),ot(this,Sa),ot(this,vl),ot(this,Dr),ot(this,il),ot(this,We,void 0),ot(this,$e,void 0),ot(this,gl,void 0),ot(this,Dn,void 0),ot(this,on,null),ot(this,tn,null),ot(this,gr,Math.floor(Date.now()/1e3)+Q1),ot(this,yr,[]),ot(this,Ru,1),ot(this,Es,[]),ot(this,As,[]),ot(this,ya,!1),pt(this,uh,ym).call(this,i),i.video=va(i.video),i.audio=va(i.audio),i.fastStart=va(i.fastStart),this.target=i.target,sn(this,We,{firstTimestampBehavior:"strict",...i}),i.target instanceof gm)sn(this,$e,new j1(i.target));else if(i.target instanceof bm)sn(this,$e,new Au(i.target));else if(i.target instanceof X1)sn(this,$e,new Y1(i.target));else throw new Error(`Invalid target: ${i.target}`);pt(this,fh,wm).call(this),pt(this,dh,Sm).call(this)}addVideoChunk(i,e,t,n){if(!(i instanceof EncodedVideoChunk))throw new TypeError("addVideoChunk's first argument (sample) must be of type EncodedVideoChunk.");if(e&&typeof e!="object")throw new TypeError("addVideoChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addVideoChunk's third argument (timestamp), when provided, must be a non-negative real number.");if(n!==void 0&&!Number.isFinite(n))throw new TypeError("addVideoChunk's fourth argument (compositionTimeOffset), when provided, must be a real number.");let s=new Uint8Array(i.byteLength);i.copyTo(s),this.addVideoChunkRaw(s,i.type,t??i.timestamp,i.duration,e,n)}addVideoChunkRaw(i,e,t,n,s,r){if(!(i instanceof Uint8Array))throw new TypeError("addVideoChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addVideoChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addVideoChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addVideoChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addVideoChunkRaw's fifth argument (meta), when provided, must be an object.");if(r!==void 0&&!Number.isFinite(r))throw new TypeError("addVideoChunkRaw's sixth argument (compositionTimeOffset), when provided, must be a real number.");if(pt(this,il,mh).call(this),!z(this,We).video)throw new Error("No video track declared.");if(typeof z(this,We).fastStart=="object"&&z(this,on).samples.length===z(this,We).fastStart.expectedVideoChunks)throw new Error(`Cannot add more video chunks than specified in 'fastStart' (${z(this,We).fastStart.expectedVideoChunks}).`);let a=pt(this,nl,ph).call(this,z(this,on),i,e,t,n,s,r);if(z(this,We).fastStart==="fragmented"&&z(this,tn)){for(;z(this,As).length>0&&z(this,As)[0].decodeTimestamp<=a.decodeTimestamp;){let o=z(this,As).shift();pt(this,fi,ki).call(this,z(this,tn),o)}a.decodeTimestamp<=z(this,tn).lastDecodeTimestamp?pt(this,fi,ki).call(this,z(this,on),a):z(this,Es).push(a)}else pt(this,fi,ki).call(this,z(this,on),a)}addAudioChunk(i,e,t){if(!(i instanceof EncodedAudioChunk))throw new TypeError("addAudioChunk's first argument (sample) must be of type EncodedAudioChunk.");if(e&&typeof e!="object")throw new TypeError("addAudioChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addAudioChunk's third argument (timestamp), when provided, must be a non-negative real number.");let n=new Uint8Array(i.byteLength);i.copyTo(n),this.addAudioChunkRaw(n,i.type,t??i.timestamp,i.duration,e)}addAudioChunkRaw(i,e,t,n,s){if(!(i instanceof Uint8Array))throw new TypeError("addAudioChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addAudioChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addAudioChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addAudioChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addAudioChunkRaw's fifth argument (meta), when provided, must be an object.");if(pt(this,il,mh).call(this),!z(this,We).audio)throw new Error("No audio track declared.");if(typeof z(this,We).fastStart=="object"&&z(this,tn).samples.length===z(this,We).fastStart.expectedAudioChunks)throw new Error(`Cannot add more audio chunks than specified in 'fastStart' (${z(this,We).fastStart.expectedAudioChunks}).`);let r=pt(this,nl,ph).call(this,z(this,tn),i,e,t,n,s);if(z(this,We).fastStart==="fragmented"&&z(this,on)){for(;z(this,Es).length>0&&z(this,Es)[0].decodeTimestamp<=r.decodeTimestamp;){let a=z(this,Es).shift();pt(this,fi,ki).call(this,z(this,on),a)}r.decodeTimestamp<=z(this,on).lastDecodeTimestamp?pt(this,fi,ki).call(this,z(this,tn),r):z(this,As).push(r)}else pt(this,fi,ki).call(this,z(this,tn),r)}finalize(){if(z(this,ya))throw new Error("Cannot finalize a muxer more than once.");if(z(this,We).fastStart==="fragmented"){for(let e of z(this,Es))pt(this,fi,ki).call(this,z(this,on),e);for(let e of z(this,As))pt(this,fi,ki).call(this,z(this,tn),e);pt(this,vl,Du).call(this,!1)}else z(this,on)&&pt(this,Sa,bl).call(this,z(this,on)),z(this,tn)&&pt(this,Sa,bl).call(this,z(this,tn));let i=[z(this,on),z(this,tn)].filter(Boolean);if(z(this,We).fastStart==="in-memory"){let e;for(let n=0;n<2;n++){let s=Qo(i,z(this,gr)),r=z(this,$e).measureBox(s);e=z(this,$e).measureBox(z(this,Dn));let a=z(this,$e).pos+r+e;for(let o of z(this,yr)){o.offset=a;for(let{data:l}of o.samples)a+=l.byteLength,e+=l.byteLength}if(a<2**32)break;e>=2**32&&(z(this,Dn).largeSize=!0)}let t=Qo(i,z(this,gr));z(this,$e).writeBox(t),z(this,Dn).size=e,z(this,$e).writeBox(z(this,Dn));for(let n of z(this,yr))for(let s of n.samples)z(this,$e).write(s.data),s.data=null}else if(z(this,We).fastStart==="fragmented"){let e=z(this,$e).pos,t=B1(i);z(this,$e).writeBox(t);let n=z(this,$e).pos-e;z(this,$e).seek(z(this,$e).pos-4),z(this,$e).writeU32(n)}else{let e=z(this,$e).offsets.get(z(this,Dn)),t=z(this,$e).pos-e;z(this,Dn).size=t,z(this,Dn).largeSize=t>=2**32,z(this,$e).patchBox(z(this,Dn));let n=Qo(i,z(this,gr));if(typeof z(this,We).fastStart=="object"){z(this,$e).seek(z(this,gl)),z(this,$e).writeBox(n);let s=e-z(this,$e).pos;z(this,$e).writeBox(Qg(s))}else z(this,$e).writeBox(n)}pt(this,Dr,so).call(this),z(this,$e).finalize(),sn(this,ya,!0)}};We=new WeakMap;$e=new WeakMap;gl=new WeakMap;Dn=new WeakMap;on=new WeakMap;tn=new WeakMap;gr=new WeakMap;yr=new WeakMap;Ru=new WeakMap;Es=new WeakMap;As=new WeakMap;ya=new WeakMap;uh=new WeakSet;ym=function(i){if(typeof i!="object")throw new TypeError("The muxer requires an options object to be passed to its constructor.");if(!(i.target instanceof Gl))throw new TypeError("The target must be provided and an instance of Target.");if(i.video){if(!J1.includes(i.video.codec))throw new TypeError(`Unsupported video codec: ${i.video.codec}`);if(!Number.isInteger(i.video.width)||i.video.width<=0)throw new TypeError(`Invalid video width: ${i.video.width}. Must be a positive integer.`);if(!Number.isInteger(i.video.height)||i.video.height<=0)throw new TypeError(`Invalid video height: ${i.video.height}. Must be a positive integer.`);const e=i.video.rotation;if(typeof e=="number"&&![0,90,180,270].includes(e))throw new TypeError(`Invalid video rotation: ${e}. Has to be 0, 90, 180 or 270.`);if(Array.isArray(e)&&(e.length!==9||e.some(t=>typeof t!="number")))throw new TypeError(`Invalid video transformation matrix: ${e.join()}`);if(i.video.frameRate!==void 0&&(!Number.isInteger(i.video.frameRate)||i.video.frameRate<=0))throw new TypeError(`Invalid video frame rate: ${i.video.frameRate}. Must be a positive integer.`)}if(i.audio){if(!Z1.includes(i.audio.codec))throw new TypeError(`Unsupported audio codec: ${i.audio.codec}`);if(!Number.isInteger(i.audio.numberOfChannels)||i.audio.numberOfChannels<=0)throw new TypeError(`Invalid number of audio channels: ${i.audio.numberOfChannels}. Must be a positive integer.`);if(!Number.isInteger(i.audio.sampleRate)||i.audio.sampleRate<=0)throw new TypeError(`Invalid audio sample rate: ${i.audio.sampleRate}. Must be a positive integer.`)}if(i.firstTimestampBehavior&&!eb.includes(i.firstTimestampBehavior))throw new TypeError(`Invalid first timestamp behavior: ${i.firstTimestampBehavior}`);if(typeof i.fastStart=="object"){if(i.video){if(i.fastStart.expectedVideoChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedVideoChunks'.");if(!Number.isInteger(i.fastStart.expectedVideoChunks)||i.fastStart.expectedVideoChunks<0)throw new TypeError("'expectedVideoChunks' must be a non-negative integer.")}if(i.audio){if(i.fastStart.expectedAudioChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedAudioChunks'.");if(!Number.isInteger(i.fastStart.expectedAudioChunks)||i.fastStart.expectedAudioChunks<0)throw new TypeError("'expectedAudioChunks' must be a non-negative integer.")}}else if(![!1,"in-memory","fragmented"].includes(i.fastStart))throw new TypeError("'fastStart' option must be false, 'in-memory', 'fragmented' or an object.");if(i.minFragmentDuration!==void 0&&(!Number.isFinite(i.minFragmentDuration)||i.minFragmentDuration<0))throw new TypeError("'minFragmentDuration' must be a non-negative number.")};dh=new WeakSet;Sm=function(){if(z(this,$e).writeBox(Zg({holdsAvc:z(this,We).video?.codec==="avc",fragmented:z(this,We).fastStart==="fragmented"})),sn(this,gl,z(this,$e).pos),z(this,We).fastStart==="in-memory")sn(this,Dn,oh(!1));else if(z(this,We).fastStart!=="fragmented"){if(typeof z(this,We).fastStart=="object"){let i=pt(this,Cu,Mm).call(this);z(this,$e).seek(z(this,$e).pos+i)}sn(this,Dn,oh(!0)),z(this,$e).writeBox(z(this,Dn))}pt(this,Dr,so).call(this)};Cu=new WeakSet;Mm=function(){if(typeof z(this,We).fastStart!="object")return;let i=0,e=[z(this,We).fastStart.expectedVideoChunks,z(this,We).fastStart.expectedAudioChunks];for(let t of e)t&&(i+=8*Math.ceil(2/3*t),i+=4*t,i+=12*Math.ceil(2/3*t),i+=4*t,i+=8*t);return i+=4096,i};fh=new WeakSet;wm=function(){if(z(this,We).video&&sn(this,on,{id:1,info:{type:"video",codec:z(this,We).video.codec,width:z(this,We).video.width,height:z(this,We).video.height,rotation:z(this,We).video.rotation??0,decoderConfig:null},timescale:z(this,We).video.frameRate??57600,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),z(this,We).audio&&(sn(this,tn,{id:z(this,We).video?2:1,info:{type:"audio",codec:z(this,We).audio.codec,numberOfChannels:z(this,We).audio.numberOfChannels,sampleRate:z(this,We).audio.sampleRate,decoderConfig:null},timescale:z(this,We).audio.sampleRate,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),z(this,We).audio.codec==="aac")){let i=pt(this,Pu,Tm).call(this,2,z(this,We).audio.sampleRate,z(this,We).audio.numberOfChannels);z(this,tn).info.decoderConfig={codec:z(this,We).audio.codec,description:i,numberOfChannels:z(this,We).audio.numberOfChannels,sampleRate:z(this,We).audio.sampleRate}}};Pu=new WeakSet;Tm=function(i,e,t){let s=[96e3,88200,64e3,48e3,44100,32e3,24e3,22050,16e3,12e3,11025,8e3,7350].indexOf(e),r=t,a="";a+=i.toString(2).padStart(5,"0"),a+=s.toString(2).padStart(4,"0"),s===15&&(a+=e.toString(2).padStart(24,"0")),a+=r.toString(2).padStart(4,"0");let o=Math.ceil(a.length/8)*8;a=a.padEnd(o,"0");let l=new Uint8Array(a.length/8);for(let c=0;c<a.length;c+=8)l[c/8]=parseInt(a.slice(c,c+8),2);return l};nl=new WeakSet;ph=function(i,e,t,n,s,r,a){let o=n/1e6,l=(n-(a??0))/1e6,c=s/1e6,h=pt(this,Lu,Em).call(this,o,l,i);return o=h.presentationTimestamp,l=h.decodeTimestamp,r?.decoderConfig&&(i.info.decoderConfig===null?i.info.decoderConfig=r.decoderConfig:Object.assign(i.info.decoderConfig,r.decoderConfig)),{presentationTimestamp:o,decodeTimestamp:l,duration:c,data:e,size:e.byteLength,type:t,timescaleUnitsToNextSample:yi(c,i.timescale)}};fi=new WeakSet;ki=function(i,e){z(this,We).fastStart!=="fragmented"&&i.samples.push(e);const t=yi(e.presentationTimestamp-e.decodeTimestamp,i.timescale);if(i.lastTimescaleUnits!==null){let s=yi(e.decodeTimestamp,i.timescale,!1),r=Math.round(s-i.lastTimescaleUnits);if(i.lastTimescaleUnits+=r,i.lastSample.timescaleUnitsToNextSample=r,z(this,We).fastStart!=="fragmented"){let a=fl(i.timeToSampleTable);a.sampleCount===1?(a.sampleDelta=r,a.sampleCount++):a.sampleDelta===r?a.sampleCount++:(a.sampleCount--,i.timeToSampleTable.push({sampleCount:2,sampleDelta:r}));const o=fl(i.compositionTimeOffsetTable);o.sampleCompositionTimeOffset===t?o.sampleCount++:i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t})}}else i.lastTimescaleUnits=0,z(this,We).fastStart!=="fragmented"&&(i.timeToSampleTable.push({sampleCount:1,sampleDelta:yi(e.duration,i.timescale)}),i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t}));i.lastSample=e;let n=!1;if(!i.currentChunk)n=!0;else{let s=e.presentationTimestamp-i.currentChunk.startTimestamp;if(z(this,We).fastStart==="fragmented"){let r=z(this,on)??z(this,tn);const a=z(this,We).minFragmentDuration??1;i===r&&e.type==="key"&&s>=a&&(n=!0,pt(this,vl,Du).call(this))}else n=s>=.5}n&&(i.currentChunk&&pt(this,Sa,bl).call(this,i),i.currentChunk={startTimestamp:e.presentationTimestamp,samples:[]}),i.currentChunk.samples.push(e)};Lu=new WeakSet;Em=function(i,e,t){const n=z(this,We).firstTimestampBehavior==="strict",s=t.lastDecodeTimestamp===-1;if(n&&s&&e!==0)throw new Error(`The first chunk for your media track must have a timestamp of 0 (received DTS=${e}).Non-zero first timestamps are often caused by directly piping frames or audio data from a MediaStreamTrack into the encoder. Their timestamps are typically relative to the age of thedocument, which is probably what you want.

If you want to offset all timestamps of a track such that the first one is zero, set firstTimestampBehavior: 'offset' in the options.
`);if(z(this,We).firstTimestampBehavior==="offset"||z(this,We).firstTimestampBehavior==="cross-track-offset"){t.firstDecodeTimestamp===void 0&&(t.firstDecodeTimestamp=e);let a;z(this,We).firstTimestampBehavior==="offset"?a=t.firstDecodeTimestamp:a=Math.min(z(this,on)?.firstDecodeTimestamp??1/0,z(this,tn)?.firstDecodeTimestamp??1/0),e-=a,i-=a}if(e<t.lastDecodeTimestamp)throw new Error(`Timestamps must be monotonically increasing (DTS went from ${t.lastDecodeTimestamp*1e6} to ${e*1e6}).`);return t.lastDecodeTimestamp=e,{presentationTimestamp:i,decodeTimestamp:e}};Sa=new WeakSet;bl=function(i){if(z(this,We).fastStart==="fragmented")throw new Error("Can't finalize individual chunks if 'fastStart' is set to 'fragmented'.");if(i.currentChunk){if(i.finalizedChunks.push(i.currentChunk),z(this,yr).push(i.currentChunk),(i.compactlyCodedChunkTable.length===0||fl(i.compactlyCodedChunkTable).samplesPerChunk!==i.currentChunk.samples.length)&&i.compactlyCodedChunkTable.push({firstChunk:i.finalizedChunks.length,samplesPerChunk:i.currentChunk.samples.length}),z(this,We).fastStart==="in-memory"){i.currentChunk.offset=0;return}i.currentChunk.offset=z(this,$e).pos;for(let e of i.currentChunk.samples)z(this,$e).write(e.data),e.data=null;pt(this,Dr,so).call(this)}};vl=new WeakSet;Du=function(i=!0){if(z(this,We).fastStart!=="fragmented")throw new Error("Can't finalize a fragment unless 'fastStart' is set to 'fragmented'.");let e=[z(this,on),z(this,tn)].filter(o=>o&&o.currentChunk);if(e.length===0)return;let t=$g(this,Ru)._++;if(t===1){let o=Qo(e,z(this,gr),!0);z(this,$e).writeBox(o)}let n=z(this,$e).pos,s=Bd(t,e);z(this,$e).writeBox(s);{let o=oh(!1),l=0;for(let h of e)for(let u of h.currentChunk.samples)l+=u.size;let c=z(this,$e).measureBox(o)+l;c>=2**32&&(o.largeSize=!0,c=z(this,$e).measureBox(o)+l),o.size=c,z(this,$e).writeBox(o)}for(let o of e){o.currentChunk.offset=z(this,$e).pos,o.currentChunk.moofOffset=n;for(let l of o.currentChunk.samples)z(this,$e).write(l.data),l.data=null}let r=z(this,$e).pos;z(this,$e).seek(z(this,$e).offsets.get(s));let a=Bd(t,e);z(this,$e).writeBox(a),z(this,$e).seek(r);for(let o of e)o.finalizedChunks.push(o.currentChunk),z(this,yr).push(o.currentChunk),o.currentChunk=null;i&&pt(this,Dr,so).call(this)};Dr=new WeakSet;so=function(){z(this,$e)instanceof Au&&z(this,$e).flush()};il=new WeakSet;mh=function(){if(z(this,ya))throw new Error("Cannot add new video or audio chunks after the file has been finalized.")};const Am=30,ac=[Am,24,20,15,10];class zd{level=0;due=-1/0;pressure=0;healthySince=0;previousDraw=-1/0;get interval(){return 1e6/ac[this.level]}next(e,t){const n=e-this.previousDraw;this.previousDraw=e;const s=Math.min(n/2,this.interval*.45);if(e+s<this.due)return;const r=t>=2,a=Number.isFinite(this.due)&&e-this.due>this.interval*.8,o=r||a||n>this.interval*1.08;if(this.pressure=o?this.pressure+2:Math.max(0,this.pressure-1),(o||t||n>1e6/ac[Math.max(0,this.level-1)]*1.03)&&(this.healthySince=e),this.pressure>=6?(this.level=Math.min(ac.length-1,this.level+1),this.pressure=0):this.level&&e-this.healthySince>=4e6&&(this.level--,this.healthySince=e),r){this.due=e+this.interval;return}const l=Math.abs(e-this.due)<=this.interval/2?this.due:e;return this.due=l+this.interval,{timestamp:Math.round(l),duration:Math.round(this.interval)}}}const nb=3e7;class ib{video=[];audio=[];bytes=0;latest=0;expire(e){this.latest=Math.max(this.latest,e);const t=this.latest-nb;for(;;){for(;this.video.length&&(this.video[0].timestamp<t||this.video[0].type!=="key");)this.bytes-=this.video.shift().byteLength;const n=this.video[0]?.timestamp??t;for(;this.audio.length&&(this.audio[0].timestamp<n||!this.video.length&&this.bytes>16e6);)this.bytes-=this.audio.shift().byteLength;if(this.bytes<=16e6||!this.video.length)break;this.bytes-=this.video.shift().byteLength}}pushVideo(e){this.video.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}pushAudio(e){this.audio.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}clear(){this.video.length=this.audio.length=this.bytes=this.latest=0}}const _i=48e3;class sb{lanes={mic:new Float32Array(_i*30),speaker:new Float32Array(_i*30)};end={mic:0,speaker:0};cursor=0;append(e,t,n,s){const r=this.lanes[e];if(!n){r.fill(0),this.end[e]=0;return}if(n<3e3||n>384e3||!Number.isFinite(n))return;let a=Math.max(this.end[e],this.cursor,s);const o=Math.min(Math.floor(t.length*_i/n),this.cursor+r.length-a);for(let l=0;l<o;l++)r[a++%r.length]=t[Math.floor(l*n/_i)];this.end[e]=a}take(e){const t=new Float32Array(e),{mic:n,speaker:s}=this.lanes;for(let r=0;r<e;r++){const a=this.cursor++%n.length;t[r]=Math.max(-1,Math.min(1,n[a]+s[a])),n[a]=s[a]=0}return t}}let Rm;function Gd(i){Rm=i}function oc(i,e,t){Rm?.(i,e,t)}const rs=1280,fr=720,Hd={codec:"avc1.42001f",width:rs,height:fr,bitrate:25e5,framerate:Am,latencyMode:"realtime",avc:{format:"avc"}},Vd={codec:"mp4a.40.2",sampleRate:_i,numberOfChannels:1,bitrate:96e3},vs=()=>Math.round(performance.now()*1e3);let Xr="";const rb=(i,e)=>{Xr&&URL.revokeObjectURL(Xr);const t=document.createElement("a"),n=URL.createObjectURL(i);t.href=Xr=n,t.download=e,t.click(),window.setTimeout(()=>{Xr===n&&(URL.revokeObjectURL(n),Xr="")},1e4)};function ab(i,e,t,n){const s=document.createElement("canvas");s.width=rs,s.height=fr;const r=s.getContext("2d",{alpha:!1}),a=document.querySelector("#download"),o=document.getElementById("replay-seconds"),l=document.querySelector("#share"),c=document.getElementById("buffer"),h=document.getElementById("lamp-name"),u=document.createElement("canvas");u.width=924,u.height=128;const d=u.getContext("2d");let f="";function m(){const he=h.textContent||"Robot";he!==f&&(f=he,d.clearRect(0,0,u.width,u.height),d.shadowColor="#000a",d.shadowBlur=7,d.fillStyle="white",d.font="600 28px system-ui",d.fillText(he,20,44,880),d.font="600 20px system-ui",d.fillText("PhysicalAI",20,104)),r.drawImage(u,0,0,924,68,12,8,924,68),r.drawImage(u,0,68,160,60,12,652,160,60)}const b=new ib;let g,p,x,y,v=0,M=0,w=new zd,_=-1/0,S=0,L="",A=0,R=0,N=!1,I=!1,C;const U=[];function B(he,V=!1,ce=0){V&&vs()<R||c.textContent===he&&a.disabled===!V||(a.disabled=l.disabled=!V,c.textContent=he,o.textContent=ce?ce+" s":"",a.title=he,l.title=V?"Download MP4 and open an X draft. Attach the file yourself.":he)}function H(){++M,R=0,C=void 0,Gd();for(const he of U.splice(0))he();clearInterval(v),g?.state==="configured"&&g.close(),p?.state==="configured"&&p.close(),g=p=x=y=void 0,b.clear(),r.clearRect(0,0,rs,fr),L="",w=new zd,_=-1/0,B("Replay waiting"),queueMicrotask(n)}function J(he){const V=new sb,ce=()=>Math.max(0,Math.round((vs()-S)*_i/1e6)),Me=(me,te,se)=>{he===M&&e[me]&&V.append(me,te,se,ce())};Gd(Me);function Re(me,te){return i.subscribe(te,se=>{const{audio:le,pcm_b64:De}=se??{};if(le?.sample_format!=="S16LE"||!De||!(le.channels>=1&&le.channels<=8))return;let $;try{$=atob(De)}catch{return}const ae=new Float32Array(Math.floor($.length/(2*le.channels)));for(let oe=0;oe<ae.length;oe++){const _e=oe*2*le.channels;ae[oe]=(($.charCodeAt(_e+1)<<24|$.charCodeAt(_e)<<16)>>16)/32768}Me(me,ae,le.sample_rate)})}if(i.info?.name!=="simulated lamp-bridge"){const me=new Map,te=(se,le)=>{const De=me.get(se);!e[se]||De?.topic===le||(De?.release(),me.delete(se),le&&me.set(se,{topic:le,release:Re(se,le)}))};C=()=>{const se=[...i.channels.values()].filter(le=>le.schemaName?.endsWith("/Audio")).map(le=>le.topic).sort();te("mic",se.find(le=>/(^|\/)mic(rophone)?\d*\/audio$/.test(le))),te("speaker",se.find(le=>/(^|\/)speaker\d*\/play$/.test(le)))},C(),U.push(()=>{for(const se of me.values())se.release()})}p=new AudioEncoder({output(me,te){he===M&&(te?.decoderConfig&&(y=te),b.pushAudio(me))},error(){he===M&&(I=!1,G())}}),p.configure(Vd);const de=()=>{if(he!==M||!p||p.state!=="configured")return;const me=ce();if(me-V.cursor>_i*30){G();return}let te=6-p.encodeQueueSize;for(;te-- >0&&V.cursor+1024<=me;){const se=S+Math.round(1e6*V.cursor/_i),le=new AudioData({format:"f32",sampleRate:_i,numberOfFrames:1024,numberOfChannels:1,timestamp:se,data:V.take(1024)});try{p.encode(le)}finally{le.close()}}};p.ondequeue=de,v=window.setInterval(de,40)}function G(){if(H(),!N){B("Replay needs WebCodecs and H.264 on localhost or HTTPS");return}if(i.state.phase!=="open"||document.hidden)return;const he=M;S=vs(),g=new VideoEncoder({output(V,ce){if(he!==M)return;ce?.decoderConfig&&(x=ce),b.pushVideo(V);const Me=b.video[0];if(!Me||!x||b.video.length<2)B("Waiting for a fresh frame");else{const Re=Math.ceil((V.timestamp-Me.timestamp)/1e6);B("Last "+Re+" s in memory"+(p?"":" · silent"),!0,Re)}},error(V){he===M&&(H(),B(V.message))}}),g.configure(Hd),I&&(e.mic||e.speaker)&&J(he),U.push(i.subscribe("voice/said",V=>{const ce=V?.text;typeof ce=="string"&&(L=ce,A=vs())}))}function j(he){const V=vs();if(g?.state!=="configured"||!he.width||!he.height)return;const ce=w.next(V,g.encodeQueueSize);if(!ce)return;const Me=Math.max(rs/he.width,fr/he.height),Re=he.width*Me,de=he.height*Me;if(r.drawImage(he,(rs-Re)/2,(fr-de)/2,Re,de),e.camera&&t.complete&&t.naturalWidth&&t.dataset.stale==="false"&&(r.save(),r.beginPath(),r.roundRect(1024,26,224,168,16),r.clip(),r.drawImage(t,1024,26,224,168),r.restore()),m(),L&&V-A<48e5){r.font="500 30px system-ui",r.textAlign="center";const se=Math.min(960,r.measureText(L).width+44);r.fillStyle="#111820cd",r.beginPath(),r.roundRect((rs-se)/2,608,se,64,18),r.fill(),r.fillStyle="#fff4de",r.fillText(L,rs/2,650,se-36)}const me=new VideoFrame(s,ce),te=ce.timestamp-_>=1e6;try{g.encode(me,{keyFrame:te})}finally{me.close()}te&&(_=ce.timestamp)}function Y(he){if(b.expire(vs()),b.video.length<2||!x){B("Waiting for a fresh frame");return}const V=b.video[0].timestamp,ce=b.video.at(-1),Me=ce.timestamp+(ce.duration??0),Re=b.audio.filter(le=>le.timestamp>=V&&le.timestamp<Me),de=Re.length>0&&!!y,me=new gm,te={expectedVideoChunks:b.video.length,expectedAudioChunks:Re.length},se=new tb({target:me,fastStart:te,firstTimestampBehavior:"cross-track-offset",video:{codec:"avc",width:rs,height:fr},audio:de?{codec:"aac",numberOfChannels:1,sampleRate:_i}:void 0});if(b.video.forEach((le,De)=>se.addVideoChunk(le,De===0?x:void 0,le.timestamp-V)),de&&Re.forEach((le,De)=>se.addAudioChunk(le,De===0?y:void 0,le.timestamp-V)),se.finalize(),rb(new Blob([me.buffer],{type:"video/mp4"}),"physicalai-replay.mp4"),he){const le=new URL("https://x.com/intent/post");le.searchParams.set("text","I taught "+h.textContent+" a trick with PhysicalAI! #LampHackathon"),window.open(le,"_blank","noopener,noreferrer")}}function pe(he){R=0;try{Y(he)}catch{B("Could not save the MP4. Try again.",!0),R=vs()+3e6}}return a.onclick=()=>pe(!1),l.onclick=()=>pe(!0),document.addEventListener("visibilitychange",G),window.addEventListener("pagehide",H),typeof VideoEncoder<"u"&&Promise.all([VideoEncoder.isConfigSupported(Hd),typeof AudioEncoder>"u"?void 0:AudioEncoder.isConfigSupported(Vd).catch(()=>{})]).then(([he,V])=>{N=!!he.supported,I=!!V?.supported,G()}).catch(()=>B("MP4 unavailable")),G(),{frame:j,restart:G,channels:()=>C?.(),active:()=>g?.state==="configured"}}/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */const Nu="187",Sr={ROTATE:0,DOLLY:1,PAN:2},br={ROTATE:0,PAN:1,DOLLY_PAN:2,DOLLY_ROTATE:3},ob=0,Wd=1,lb=2,Ma=1,cb=2,ua=3,hs=0,mn=1,Un=2,wn=0,wa=1,Ia=2,qd=3,Xd=4,Cm=5,xi=100,hb=101,ub=102,db=103,fb=104,da=200,pb=201,mb=202,gb=203,Pm=204,Lm=205,gh=206,bb=207,bh=208,vb=209,_b=210,xb=211,yb=212,Sb=213,Mb=214,vh=0,_h=1,xh=2,Fa=3,yh=4,Sh=5,Mh=6,wh=7,Dm=0,wb=1,Tb=2,Ki=0,Nm=1,Im=2,Fm=3,Ua=4,Um=5,_l=6,Om=7,jd="attached",Eb="detached",km=300,Us=301,Oa=302,Ta=303,lc=304,Zn=1e3,On=1001,ka=1002,zt=1003,Bm=1004,fa=1005,Bt=1006,sl=1007,ri=1008,En=1009,zm=1010,Gm=1011,Ba=1012,Iu=1013,wi=1014,An=1015,$t=1016,Fu=1017,Uu=1018,Os=1020,Hm=35902,Vm=35899,Wm=1021,qm=1022,jn=1023,us=1026,Wi=1027,Ou=1028,ku=1029,ks=1030,Bu=1031,zu=1033,rl=33776,al=33777,ol=33778,ll=33779,Th=35840,Eh=35841,Ah=35842,Rh=35843,Ch=36196,Ph=37492,Lh=37496,Dh=37488,Nh=37489,xl=37490,Ih=37491,Fh=37808,Uh=37809,Oh=37810,kh=37811,Bh=37812,zh=37813,Gh=37814,Hh=37815,Vh=37816,Wh=37817,qh=37818,Xh=37819,jh=37820,Kh=37821,$h=36492,Yh=36494,Jh=36495,Zh=36283,Qh=36284,yl=36285,eu=36286,za=2300,Ga=2301,cc=2302,Kd=2303,$d=2400,Yd=2401,Jd=2402,Ab=2500,Rb=0,Xm=1,tu=2,Cb=3200,Sl=0,Pb=1,ls="",Ot="srgb",Cn="srgb-linear",Ml="linear",Tt="srgb",hc=7680,Lb=519,Db=512,Nb=513,Ib=514,jm=515,Fb=516,Ub=517,Km=518,$m=519,Ym=35044,Zd="300 es",ai=2e3,Ha=2001;function Ob(i){for(let e=i.length-1;e>=0;--e)if(i[e]>=65535)return!0;return!1}function kb(i){return ArrayBuffer.isView(i)&&!(i instanceof DataView)}function Va(i){return document.createElementNS("http://www.w3.org/1999/xhtml",i)}function Bb(){const i=Va("canvas");return i.style.display="block",i}const Qd={};function wl(...i){const e="THREE."+i.shift();console.log(e,...i)}function Jm(i){const e=i[0];if(typeof e=="string"&&e.startsWith("TSL:")){const t=i[1];t&&t.isStackTrace?i[0]+=" "+t.getLocation():i[1]='Stack trace not available. Enable "THREE.Node.captureStackTrace" to capture stack traces.'}return i}function Ge(...i){i=Jm(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.warn(t.getError(e)):console.warn(e,...i)}}function Ke(...i){i=Jm(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.error(t.getError(e)):console.error(e,...i)}}function Mr(...i){const e=i.join(" ");e in Qd||(Qd[e]=!0,Ge(...i))}function zb(i,e,t){return new Promise(function(n,s){function r(){switch(i.clientWaitSync(e,i.SYNC_FLUSH_COMMANDS_BIT,0)){case i.WAIT_FAILED:s();break;case i.TIMEOUT_EXPIRED:setTimeout(r,t);break;default:n()}}setTimeout(r,t)})}const Gb={[vh]:vh,[xh]:Mh,[yh]:yh,[Fa]:Sh,[_h]:_h,[Mh]:xh,[wh]:wh,[Sh]:Fa};class ps{addEventListener(e,t){this._listeners===void 0&&(this._listeners={});const n=this._listeners;n[e]===void 0&&(n[e]=[]),n[e].indexOf(t)===-1&&n[e].push(t)}hasEventListener(e,t){const n=this._listeners;return n===void 0?!1:n[e]!==void 0&&n[e].indexOf(t)!==-1}removeEventListener(e,t){const n=this._listeners;if(n===void 0)return;const s=n[e];if(s!==void 0){const r=s.indexOf(t);r!==-1&&s.splice(r,1)}}dispatchEvent(e){const t=this._listeners;if(t===void 0)return;const n=t[e.type];if(n!==void 0){e.target=this;const s=n.slice(0);for(let r=0,a=s.length;r<a;r++)s[r].call(this,e);e.target=null}}}const hn=["00","01","02","03","04","05","06","07","08","09","0a","0b","0c","0d","0e","0f","10","11","12","13","14","15","16","17","18","19","1a","1b","1c","1d","1e","1f","20","21","22","23","24","25","26","27","28","29","2a","2b","2c","2d","2e","2f","30","31","32","33","34","35","36","37","38","39","3a","3b","3c","3d","3e","3f","40","41","42","43","44","45","46","47","48","49","4a","4b","4c","4d","4e","4f","50","51","52","53","54","55","56","57","58","59","5a","5b","5c","5d","5e","5f","60","61","62","63","64","65","66","67","68","69","6a","6b","6c","6d","6e","6f","70","71","72","73","74","75","76","77","78","79","7a","7b","7c","7d","7e","7f","80","81","82","83","84","85","86","87","88","89","8a","8b","8c","8d","8e","8f","90","91","92","93","94","95","96","97","98","99","9a","9b","9c","9d","9e","9f","a0","a1","a2","a3","a4","a5","a6","a7","a8","a9","aa","ab","ac","ad","ae","af","b0","b1","b2","b3","b4","b5","b6","b7","b8","b9","ba","bb","bc","bd","be","bf","c0","c1","c2","c3","c4","c5","c6","c7","c8","c9","ca","cb","cc","cd","ce","cf","d0","d1","d2","d3","d4","d5","d6","d7","d8","d9","da","db","dc","dd","de","df","e0","e1","e2","e3","e4","e5","e6","e7","e8","e9","ea","eb","ec","ed","ee","ef","f0","f1","f2","f3","f4","f5","f6","f7","f8","f9","fa","fb","fc","fd","fe","ff"];let ef=1234567;const Ea=Math.PI/180,Nr=180/Math.PI;function ci(){const i=Math.random()*4294967295|0,e=Math.random()*4294967295|0,t=Math.random()*4294967295|0,n=Math.random()*4294967295|0;return(hn[i&255]+hn[i>>8&255]+hn[i>>16&255]+hn[i>>24&255]+"-"+hn[e&255]+hn[e>>8&255]+"-"+hn[e>>16&15|64]+hn[e>>24&255]+"-"+hn[t&63|128]+hn[t>>8&255]+"-"+hn[t>>16&255]+hn[t>>24&255]+hn[n&255]+hn[n>>8&255]+hn[n>>16&255]+hn[n>>24&255]).toLowerCase()}function it(i,e,t){return Math.max(e,Math.min(t,i))}function Gu(i,e){return(i%e+e)%e}function Hb(i,e,t,n,s){return n+(i-e)*(s-n)/(t-e)}function Vb(i,e,t){return i!==e?(t-i)/(e-i):0}function Aa(i,e,t){return(1-t)*i+t*e}function Wb(i,e,t,n){return Aa(i,e,1-Math.exp(-t*n))}function qb(i,e=1){return e-Math.abs(Gu(i,e*2)-e)}function Xb(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*(3-2*i))}function jb(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*i*(i*(i*6-15)+10))}function Kb(i,e){return i+Math.floor(Math.random()*(e-i+1))}function $b(i,e){return i+Math.random()*(e-i)}function Yb(i){return i*(.5-Math.random())}function Jb(i){i!==void 0&&(ef=i);let e=ef+=1831565813;return e=Math.imul(e^e>>>15,e|1),e^=e+Math.imul(e^e>>>7,e|61),((e^e>>>14)>>>0)/4294967296}function Zb(i){return i*Ea}function Qb(i){return i*Nr}function ev(i){return i>0&&Number.isInteger(i)&&2**Math.round(Math.log2(i))===i}function tv(i){return Math.pow(2,Math.ceil(Math.log(i)/Math.LN2))}function Zm(i){return Math.pow(2,Math.floor(Math.log(i)/Math.LN2))}function nv(i,e,t,n,s){const r=Math.cos,a=Math.sin,o=r(t/2),l=a(t/2),c=r((e+n)/2),h=a((e+n)/2),u=r((e-n)/2),d=a((e-n)/2),f=r((n-e)/2),m=a((n-e)/2);switch(s){case"XYX":i.set(o*h,l*u,l*d,o*c);break;case"YZY":i.set(l*d,o*h,l*u,o*c);break;case"ZXZ":i.set(l*u,l*d,o*h,o*c);break;case"XZX":i.set(o*h,l*m,l*f,o*c);break;case"YXY":i.set(l*f,o*h,l*m,o*c);break;case"ZYZ":i.set(l*m,l*f,o*h,o*c);break;default:Ge("MathUtils: .setQuaternionFromProperEuler() encountered an unknown order: "+s)}}function Hl(i){switch(i.constructor){case Uint32Array:return 4294967295;case Uint16Array:return 65535;case Uint8Array:case Uint8ClampedArray:return 255;case Int32Array:return 2147483647;case Int16Array:return 32767;case Int8Array:return 127;default:return}}function Hu(i,e){if(e.constructor===Float32Array)return i;const t=Hl(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.max(i/t,-1)}function Vu(i,e){if(e.constructor===Float32Array)return i;const t=Hl(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.round(i*t)}const Wa={DEG2RAD:Ea,RAD2DEG:Nr,generateUUID:ci,clamp:it,euclideanModulo:Gu,mapLinear:Hb,inverseLerp:Vb,lerp:Aa,damp:Wb,pingpong:qb,smoothstep:Xb,smootherstep:jb,randInt:Kb,randFloat:$b,randFloatSpread:Yb,seededRandom:Jb,degToRad:Zb,radToDeg:Qb,isPowerOfTwo:ev,ceilPowerOfTwo:tv,floorPowerOfTwo:Zm,setQuaternionFromProperEuler:nv,normalize:Vu,denormalize:Hu};class re{static{this.prototype.isVector2=!0}constructor(e=0,t=0){this.x=e,this.y=t}get width(){return this.x}set width(e){this.x=e}get height(){return this.y}set height(e){this.y=e}set(e,t){return this.x=e,this.y=t,this}setScalar(e){return this.x=e,this.y=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;default:throw new Error("THREE.Vector2: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;default:throw new Error("THREE.Vector2: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y)}copy(e){return this.x=e.x,this.y=e.y,this}add(e){return this.x+=e.x,this.y+=e.y,this}addScalar(e){return this.x+=e,this.y+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this}subScalar(e){return this.x-=e,this.y-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this}multiply(e){return this.x*=e.x,this.y*=e.y,this}multiplyScalar(e){return this.x*=e,this.y*=e,this}divide(e){return this.x/=e.x,this.y/=e.y,this}divideScalar(e){return this.multiplyScalar(1/e)}applyMatrix3(e){const t=this.x,n=this.y,s=e.elements;return this.x=s[0]*t+s[3]*n+s[6],this.y=s[1]*t+s[4]*n+s[7],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this}negate(){return this.x=-this.x,this.y=-this.y,this}dot(e){return this.x*e.x+this.y*e.y}cross(e){return this.x*e.y-this.y*e.x}lengthSq(){return this.x*this.x+this.y*this.y}length(){return Math.sqrt(this.x*this.x+this.y*this.y)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)}normalize(){return this.divideScalar(this.length()||1)}angle(){return Math.atan2(-this.y,-this.x)+Math.PI}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(it(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y;return t*t+n*n}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this}equals(e){return e.x===this.x&&e.y===this.y}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this}rotateAround(e,t){const n=Math.cos(t),s=Math.sin(t),r=this.x-e.x,a=this.y-e.y;return this.x=r*n-a*s+e.x,this.y=r*s+a*n+e.y,this}random(){return this.x=Math.random(),this.y=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y}}class Qn{constructor(e=0,t=0,n=0,s=1){this.isQuaternion=!0,this._x=e,this._y=t,this._z=n,this._w=s}static slerpFlat(e,t,n,s,r,a,o){let l=n[s+0],c=n[s+1],h=n[s+2],u=n[s+3],d=r[a+0],f=r[a+1],m=r[a+2],b=r[a+3];if(u!==b||l!==d||c!==f||h!==m){let g=l*d+c*f+h*m+u*b;g<0&&(d=-d,f=-f,m=-m,b=-b,g=-g);let p=1-o;if(g<.9995){const x=Math.acos(g),y=Math.sin(x);p=Math.sin(p*x)/y,o=Math.sin(o*x)/y,l=l*p+d*o,c=c*p+f*o,h=h*p+m*o,u=u*p+b*o}else{l=l*p+d*o,c=c*p+f*o,h=h*p+m*o,u=u*p+b*o;const x=1/Math.sqrt(l*l+c*c+h*h+u*u);l*=x,c*=x,h*=x,u*=x}}e[t]=l,e[t+1]=c,e[t+2]=h,e[t+3]=u}static multiplyQuaternionsFlat(e,t,n,s,r,a){const o=n[s],l=n[s+1],c=n[s+2],h=n[s+3],u=r[a],d=r[a+1],f=r[a+2],m=r[a+3];return e[t]=o*m+h*u+l*f-c*d,e[t+1]=l*m+h*d+c*u-o*f,e[t+2]=c*m+h*f+o*d-l*u,e[t+3]=h*m-o*u-l*d-c*f,e}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get w(){return this._w}set w(e){this._w=e,this._onChangeCallback()}set(e,t,n,s){return this._x=e,this._y=t,this._z=n,this._w=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._w)}copy(e){return this._x=e.x,this._y=e.y,this._z=e.z,this._w=e.w,this._onChangeCallback(),this}setFromEuler(e,t=!0){const n=e._x,s=e._y,r=e._z,a=e._order,o=Math.cos,l=Math.sin,c=o(n/2),h=o(s/2),u=o(r/2),d=l(n/2),f=l(s/2),m=l(r/2);switch(a){case"XYZ":this._x=d*h*u+c*f*m,this._y=c*f*u-d*h*m,this._z=c*h*m+d*f*u,this._w=c*h*u-d*f*m;break;case"YXZ":this._x=d*h*u+c*f*m,this._y=c*f*u-d*h*m,this._z=c*h*m-d*f*u,this._w=c*h*u+d*f*m;break;case"ZXY":this._x=d*h*u-c*f*m,this._y=c*f*u+d*h*m,this._z=c*h*m+d*f*u,this._w=c*h*u-d*f*m;break;case"ZYX":this._x=d*h*u-c*f*m,this._y=c*f*u+d*h*m,this._z=c*h*m-d*f*u,this._w=c*h*u+d*f*m;break;case"YZX":this._x=d*h*u+c*f*m,this._y=c*f*u+d*h*m,this._z=c*h*m-d*f*u,this._w=c*h*u-d*f*m;break;case"XZY":this._x=d*h*u-c*f*m,this._y=c*f*u-d*h*m,this._z=c*h*m+d*f*u,this._w=c*h*u+d*f*m;break;default:Ge("Quaternion: .setFromEuler() encountered an unknown order: "+a)}return t===!0&&this._onChangeCallback(),this}setFromAxisAngle(e,t){const n=t/2,s=Math.sin(n);return this._x=e.x*s,this._y=e.y*s,this._z=e.z*s,this._w=Math.cos(n),this._onChangeCallback(),this}setFromRotationMatrix(e){const t=e.elements,n=t[0],s=t[4],r=t[8],a=t[1],o=t[5],l=t[9],c=t[2],h=t[6],u=t[10],d=n+o+u;if(d>0){const f=.5/Math.sqrt(d+1);this._w=.25/f,this._x=(h-l)*f,this._y=(r-c)*f,this._z=(a-s)*f}else if(n>o&&n>u){const f=2*Math.sqrt(1+n-o-u);this._w=(h-l)/f,this._x=.25*f,this._y=(s+a)/f,this._z=(r+c)/f}else if(o>u){const f=2*Math.sqrt(1+o-n-u);this._w=(r-c)/f,this._x=(s+a)/f,this._y=.25*f,this._z=(l+h)/f}else{const f=2*Math.sqrt(1+u-n-o);this._w=(a-s)/f,this._x=(r+c)/f,this._y=(l+h)/f,this._z=.25*f}return this._onChangeCallback(),this}setFromUnitVectors(e,t){let n=e.dot(t)+1;return n<1e-8?(n=0,Math.abs(e.x)>Math.abs(e.z)?(this._x=-e.y,this._y=e.x,this._z=0,this._w=n):(this._x=0,this._y=-e.z,this._z=e.y,this._w=n)):(this._x=e.y*t.z-e.z*t.y,this._y=e.z*t.x-e.x*t.z,this._z=e.x*t.y-e.y*t.x,this._w=n),this.normalize()}angleTo(e){return 2*Math.acos(Math.abs(it(this.dot(e),-1,1)))}rotateTowards(e,t){const n=this.angleTo(e);if(n===0)return this;const s=Math.min(1,t/n);return this.slerp(e,s),this}identity(){return this.set(0,0,0,1)}invert(){return this.conjugate()}conjugate(){return this._x*=-1,this._y*=-1,this._z*=-1,this._onChangeCallback(),this}dot(e){return this._x*e._x+this._y*e._y+this._z*e._z+this._w*e._w}lengthSq(){return this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w}length(){return Math.sqrt(this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w)}normalize(){let e=this.length();return e===0?(this._x=0,this._y=0,this._z=0,this._w=1):(e=1/e,this._x=this._x*e,this._y=this._y*e,this._z=this._z*e,this._w=this._w*e),this._onChangeCallback(),this}multiply(e){return this.multiplyQuaternions(this,e)}premultiply(e){return this.multiplyQuaternions(e,this)}multiplyQuaternions(e,t){const n=e._x,s=e._y,r=e._z,a=e._w,o=t._x,l=t._y,c=t._z,h=t._w;return this._x=n*h+a*o+s*c-r*l,this._y=s*h+a*l+r*o-n*c,this._z=r*h+a*c+n*l-s*o,this._w=a*h-n*o-s*l-r*c,this._onChangeCallback(),this}slerp(e,t){let n=e._x,s=e._y,r=e._z,a=e._w,o=this.dot(e);o<0&&(n=-n,s=-s,r=-r,a=-a,o=-o);let l=1-t;if(o<.9995){const c=Math.acos(o),h=Math.sin(c);l=Math.sin(l*c)/h,t=Math.sin(t*c)/h,this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+r*t,this._w=this._w*l+a*t,this._onChangeCallback()}else this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+r*t,this._w=this._w*l+a*t,this.normalize();return this}slerpQuaternions(e,t,n){return this.copy(e).slerp(t,n)}random(){const e=2*Math.PI*Math.random(),t=2*Math.PI*Math.random(),n=Math.random(),s=Math.sqrt(1-n),r=Math.sqrt(n);return this.set(s*Math.sin(e),s*Math.cos(e),r*Math.sin(t),r*Math.cos(t))}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._w===this._w}fromArray(e,t=0){return this._x=e[t],this._y=e[t+1],this._z=e[t+2],this._w=e[t+3],this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._w,e}fromBufferAttribute(e,t){return this._x=e.getX(t),this._y=e.getY(t),this._z=e.getZ(t),this._w=e.getW(t),this._onChangeCallback(),this}toJSON(){return this.toArray()}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._w}}class D{static{this.prototype.isVector3=!0}constructor(e=0,t=0,n=0){this.x=e,this.y=t,this.z=n}set(e,t,n){return n===void 0&&(n=this.z),this.x=e,this.y=t,this.z=n,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;default:throw new Error("THREE.Vector3: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;default:throw new Error("THREE.Vector3: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this}multiplyVectors(e,t){return this.x=e.x*t.x,this.y=e.y*t.y,this.z=e.z*t.z,this}applyEuler(e){return this.applyQuaternion(tf.setFromEuler(e))}applyAxisAngle(e,t){return this.applyQuaternion(tf.setFromAxisAngle(e,t))}applyMatrix3(e){const t=this.x,n=this.y,s=this.z,r=e.elements;return this.x=r[0]*t+r[3]*n+r[6]*s,this.y=r[1]*t+r[4]*n+r[7]*s,this.z=r[2]*t+r[5]*n+r[8]*s,this}applyNormalMatrix(e){return this.applyMatrix3(e).normalize()}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,r=e.elements,a=1/(r[3]*t+r[7]*n+r[11]*s+r[15]);return this.x=(r[0]*t+r[4]*n+r[8]*s+r[12])*a,this.y=(r[1]*t+r[5]*n+r[9]*s+r[13])*a,this.z=(r[2]*t+r[6]*n+r[10]*s+r[14])*a,this}applyQuaternion(e){const t=this.x,n=this.y,s=this.z,r=e.x,a=e.y,o=e.z,l=e.w,c=2*(a*s-o*n),h=2*(o*t-r*s),u=2*(r*n-a*t);return this.x=t+l*c+a*u-o*h,this.y=n+l*h+o*c-r*u,this.z=s+l*u+r*h-a*c,this}project(e){return this.applyMatrix4(e.matrixWorldInverse).applyMatrix4(e.projectionMatrix)}unproject(e){return this.applyMatrix4(e.projectionMatrixInverse).applyMatrix4(e.matrixWorld)}transformDirection(e){const t=this.x,n=this.y,s=this.z,r=e.elements;return this.x=r[0]*t+r[4]*n+r[8]*s,this.y=r[1]*t+r[5]*n+r[9]*s,this.z=r[2]*t+r[6]*n+r[10]*s,this.normalize()}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this}divideScalar(e){return this.multiplyScalar(1/e)}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this.z=it(this.z,e.z,t.z),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this.z=it(this.z,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this}cross(e){return this.crossVectors(this,e)}crossVectors(e,t){const n=e.x,s=e.y,r=e.z,a=t.x,o=t.y,l=t.z;return this.x=s*l-r*o,this.y=r*a-n*l,this.z=n*o-s*a,this}projectOnVector(e){const t=e.lengthSq();if(t===0)return this.set(0,0,0);const n=e.dot(this)/t;return this.copy(e).multiplyScalar(n)}projectOnPlane(e){return uc.copy(this).projectOnVector(e),this.sub(uc)}reflect(e){return this.sub(uc.copy(e).multiplyScalar(2*this.dot(e)))}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(it(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y,s=this.z-e.z;return t*t+n*n+s*s}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)+Math.abs(this.z-e.z)}setFromSpherical(e){return this.setFromSphericalCoords(e.radius,e.phi,e.theta)}setFromSphericalCoords(e,t,n){const s=Math.sin(t)*e;return this.x=s*Math.sin(n),this.y=Math.cos(t)*e,this.z=s*Math.cos(n),this}setFromCylindrical(e){return this.setFromCylindricalCoords(e.radius,e.theta,e.y)}setFromCylindricalCoords(e,t,n){return this.x=e*Math.sin(t),this.y=n,this.z=e*Math.cos(t),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this}setFromMatrixScale(e){const t=this.setFromMatrixColumn(e,0).length(),n=this.setFromMatrixColumn(e,1).length(),s=this.setFromMatrixColumn(e,2).length();return this.x=t,this.y=n,this.z=s,this}setFromMatrixColumn(e,t){return this.fromArray(e.elements,t*4)}setFromMatrix3Column(e,t){return this.fromArray(e.elements,t*3)}setFromEuler(e){return this.x=e._x,this.y=e._y,this.z=e._z,this}setFromColor(e){return this.x=e.r,this.y=e.g,this.z=e.b,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this}randomDirection(){const e=Math.random()*Math.PI*2,t=Math.random()*2-1,n=Math.sqrt(1-t*t);return this.x=n*Math.cos(e),this.y=t,this.z=n*Math.sin(e),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z}}const uc=new D,tf=new Qn;class nt{static{this.prototype.isMatrix3=!0}constructor(e,t,n,s,r,a,o,l,c){this.elements=[1,0,0,0,1,0,0,0,1],e!==void 0&&this.set(e,t,n,s,r,a,o,l,c)}set(e,t,n,s,r,a,o,l,c){const h=this.elements;return h[0]=e,h[1]=s,h[2]=o,h[3]=t,h[4]=r,h[5]=l,h[6]=n,h[7]=a,h[8]=c,this}identity(){return this.set(1,0,0,0,1,0,0,0,1),this}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],this}extractBasis(e,t,n){return e.setFromMatrix3Column(this,0),t.setFromMatrix3Column(this,1),n.setFromMatrix3Column(this,2),this}setFromMatrix4(e){const t=e.elements;return this.set(t[0],t[4],t[8],t[1],t[5],t[9],t[2],t[6],t[10]),this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,r=this.elements,a=n[0],o=n[3],l=n[6],c=n[1],h=n[4],u=n[7],d=n[2],f=n[5],m=n[8],b=s[0],g=s[3],p=s[6],x=s[1],y=s[4],v=s[7],M=s[2],w=s[5],_=s[8];return r[0]=a*b+o*x+l*M,r[3]=a*g+o*y+l*w,r[6]=a*p+o*v+l*_,r[1]=c*b+h*x+u*M,r[4]=c*g+h*y+u*w,r[7]=c*p+h*v+u*_,r[2]=d*b+f*x+m*M,r[5]=d*g+f*y+m*w,r[8]=d*p+f*v+m*_,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[3]*=e,t[6]*=e,t[1]*=e,t[4]*=e,t[7]*=e,t[2]*=e,t[5]*=e,t[8]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[1],s=e[2],r=e[3],a=e[4],o=e[5],l=e[6],c=e[7],h=e[8];return t*a*h-t*o*c-n*r*h+n*o*l+s*r*c-s*a*l}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],r=e[3],a=e[4],o=e[5],l=e[6],c=e[7],h=e[8],u=h*a-o*c,d=o*l-h*r,f=c*r-a*l,m=t*u+n*d+s*f;if(m===0)return this.set(0,0,0,0,0,0,0,0,0);const b=1/m;return e[0]=u*b,e[1]=(s*c-h*n)*b,e[2]=(o*n-s*a)*b,e[3]=d*b,e[4]=(h*t-s*l)*b,e[5]=(s*r-o*t)*b,e[6]=f*b,e[7]=(n*l-c*t)*b,e[8]=(a*t-n*r)*b,this}transpose(){let e;const t=this.elements;return e=t[1],t[1]=t[3],t[3]=e,e=t[2],t[2]=t[6],t[6]=e,e=t[5],t[5]=t[7],t[7]=e,this}getNormalMatrix(e){return this.setFromMatrix4(e).invert().transpose()}transposeIntoArray(e){const t=this.elements;return e[0]=t[0],e[1]=t[3],e[2]=t[6],e[3]=t[1],e[4]=t[4],e[5]=t[7],e[6]=t[2],e[7]=t[5],e[8]=t[8],this}setUvTransform(e,t,n,s,r,a,o){const l=Math.cos(r),c=Math.sin(r);return this.set(n*l,n*c,-n*(l*a+c*o)+a+e,-s*c,s*l,-s*(-c*a+l*o)+o+t,0,0,1),this}scale(e,t){return Mr("Matrix3: .scale() is deprecated. Use .makeScale() instead."),this.premultiply(dc.makeScale(e,t)),this}rotate(e){return Mr("Matrix3: .rotate() is deprecated. Use .makeRotation() instead."),this.premultiply(dc.makeRotation(-e)),this}translate(e,t){return Mr("Matrix3: .translate() is deprecated. Use .makeTranslation() instead."),this.premultiply(dc.makeTranslation(e,t)),this}makeTranslation(e,t){return e.isVector2?this.set(1,0,e.x,0,1,e.y,0,0,1):this.set(1,0,e,0,1,t,0,0,1),this}makeRotation(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,n,t,0,0,0,1),this}makeScale(e,t){return this.set(e,0,0,0,t,0,0,0,1),this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<9;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<9;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e}clone(){return new this.constructor().fromArray(this.elements)}}const dc=new nt,nf=new nt().set(.4123908,.3575843,.1804808,.212639,.7151687,.0721923,.0193308,.1191948,.9505322),sf=new nt().set(3.2409699,-1.5373832,-.4986108,-.9692436,1.8759675,.0415551,.0556301,-.203977,1.0569715);function iv(){const i={enabled:!0,workingColorSpace:Cn,spaces:{},convert:function(s,r,a){return this.enabled===!1||r===a||!r||!a||(this.spaces[r].transfer===Tt&&(s.r=$i(s.r),s.g=$i(s.g),s.b=$i(s.b)),this.spaces[r].primaries!==this.spaces[a].primaries&&(s.applyMatrix3(this.spaces[r].toXYZ),s.applyMatrix3(this.spaces[a].fromXYZ)),this.spaces[a].transfer===Tt&&(s.r=wr(s.r),s.g=wr(s.g),s.b=wr(s.b))),s},workingToColorSpace:function(s,r){return this.convert(s,this.workingColorSpace,r)},colorSpaceToWorking:function(s,r){return this.convert(s,r,this.workingColorSpace)},getPrimaries:function(s){return this.spaces[s].primaries},getTransfer:function(s){return s===ls?Ml:this.spaces[s].transfer},getToneMappingMode:function(s){return this.spaces[s].outputColorSpaceConfig.toneMappingMode||"standard"},getLuminanceCoefficients:function(s,r=this.workingColorSpace){return s.fromArray(this.spaces[r].luminanceCoefficients)},define:function(s){Object.assign(this.spaces,s)},_getMatrix:function(s,r,a){return s.copy(this.spaces[a].fromXYZ).multiply(this.spaces[r].toXYZ)},_getDrawingBufferColorSpace:function(s){return this.spaces[s].outputColorSpaceConfig.drawingBufferColorSpace},_getUnpackColorSpace:function(s=this.workingColorSpace){return this.spaces[s].workingColorSpaceConfig.unpackColorSpace}},e=[.64,.33,.3,.6,.15,.06],t=[.2126,.7152,.0722],n=[.3127,.329];return i.define({[Cn]:{primaries:e,whitePoint:n,transfer:Ml,toXYZ:nf,fromXYZ:sf,luminanceCoefficients:t,workingColorSpaceConfig:{unpackColorSpace:Ot},outputColorSpaceConfig:{drawingBufferColorSpace:Ot}},[Ot]:{primaries:e,whitePoint:n,transfer:Tt,toXYZ:nf,fromXYZ:sf,luminanceCoefficients:t,outputColorSpaceConfig:{drawingBufferColorSpace:Ot}}}),i}const ut=iv();function $i(i){return i<.04045?i*.0773993808:Math.pow(i*.9478672986+.0521327014,2.4)}function wr(i){return i<.0031308?i*12.92:1.055*Math.pow(i,.41666)-.055}let Ws;class sv{static getDataURL(e,t="image/png"){if(/^data:/i.test(e.src)||typeof HTMLCanvasElement>"u")return e.src;let n;if(e instanceof HTMLCanvasElement)n=e;else{Ws===void 0&&(Ws=Va("canvas")),Ws.width=e.width,Ws.height=e.height;const s=Ws.getContext("2d");e instanceof ImageData?s.putImageData(e,0,0):s.drawImage(e,0,0,e.width,e.height),n=Ws}return n.toDataURL(t)}static sRGBToLinear(e){if(typeof HTMLImageElement<"u"&&e instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&e instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&e instanceof ImageBitmap){const t=Va("canvas");t.width=e.width,t.height=e.height;const n=t.getContext("2d");n.drawImage(e,0,0,e.width,e.height);const s=n.getImageData(0,0,e.width,e.height),r=s.data;for(let a=0;a<r.length;a++)r[a]=$i(r[a]/255)*255;return n.putImageData(s,0,0),t}else if(e.data){const t=e.data.slice(0);for(let n=0;n<t.length;n++)t instanceof Uint8Array||t instanceof Uint8ClampedArray?t[n]=Math.floor($i(t[n]/255)*255):t[n]=$i(t[n]);return{data:t,width:e.width,height:e.height}}else return Ge("ImageUtils.sRGBToLinear(): Unsupported image type. No color space conversion applied."),e}}let rv=0;class Wu{constructor(e=null){this.isTextureSource=!0,Object.defineProperty(this,"id",{value:rv++}),this.uuid=ci(),this.data=e,this.dataReady=!0,this.version=0}getSize(e){const t=this.data;return typeof HTMLVideoElement<"u"&&t instanceof HTMLVideoElement?e.set(t.videoWidth,t.videoHeight,0):typeof VideoFrame<"u"&&t instanceof VideoFrame?e.set(t.displayWidth,t.displayHeight,0):t!==null?e.set(t.width||0,t.height||0,t.depth||0):e.set(0,0,0),e}set needsUpdate(e){e===!0&&this.version++}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.images[this.uuid]!==void 0)return e.images[this.uuid];const n={uuid:this.uuid,url:""},s=this.data;if(s!==null){let r;if(Array.isArray(s)){r=[];for(let a=0,o=s.length;a<o;a++)s[a].isDataTexture?r.push(fc(s[a].image)):r.push(fc(s[a]))}else r=fc(s);n.url=r}return t||(e.images[this.uuid]=n),n}}function fc(i){return typeof HTMLImageElement<"u"&&i instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&i instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&i instanceof ImageBitmap?sv.getDataURL(i):i.data?{data:Array.from(i.data),width:i.width,height:i.height,type:i.data.constructor.name}:(Ge("Texture: Unable to serialize Texture."),{})}let av=0;const pc=new D;class Wt extends ps{constructor(e=Wt.DEFAULT_IMAGE,t=Wt.DEFAULT_MAPPING,n=On,s=On,r=Bt,a=ri,o=jn,l=En,c=Wt.DEFAULT_ANISOTROPY,h=ls){super(),this.isTexture=!0,Object.defineProperty(this,"id",{value:av++}),this.uuid=ci(),this.name="",this.source=new Wu(e),this.mipmaps=[],this.mapping=t,this.channel=0,this.wrapS=n,this.wrapT=s,this.magFilter=r,this.minFilter=a,this.anisotropy=c,this.format=o,this.internalFormat=null,this.type=l,this.offset=new re(0,0),this.repeat=new re(1,1),this.center=new re(0,0),this.rotation=0,this.matrixAutoUpdate=!0,this.matrix=new nt,this.generateMipmaps=!0,this.mipmapsAutoUpdate=!0,this.premultiplyAlpha=!1,this.flipY=!0,this.unpackAlignment=4,this.colorSpace=h,this.userData={},this.updateRanges=[],this.version=0,this.onUpdate=null,this.renderTarget=null,this.isRenderTargetTexture=!1,this.isArrayTexture=!!(e&&e.depth&&e.depth>1),this.pmremVersion=0,this.isPMREMTexture=!1,this.normalized=!1}get width(){return this.source.getSize(pc).x}get height(){return this.source.getSize(pc).y}get depth(){return this.source.getSize(pc).z}get image(){return this.source.data}set image(e){this.source.data=e}updateMatrix(){this.matrix.setUvTransform(this.offset.x,this.offset.y,this.repeat.x,this.repeat.y,this.rotation,this.center.x,this.center.y)}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}clone(){return new this.constructor().copy(this)}copy(e){return this.name=e.name,this.source=e.source,this.mipmaps=e.mipmaps.slice(0),this.mapping=e.mapping,this.channel=e.channel,this.wrapS=e.wrapS,this.wrapT=e.wrapT,this.magFilter=e.magFilter,this.minFilter=e.minFilter,this.anisotropy=e.anisotropy,this.format=e.format,this.internalFormat=e.internalFormat,this.type=e.type,this.normalized=e.normalized,this.offset.copy(e.offset),this.repeat.copy(e.repeat),this.center.copy(e.center),this.rotation=e.rotation,this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrix.copy(e.matrix),this.generateMipmaps=e.generateMipmaps,this.mipmapsAutoUpdate=e.mipmapsAutoUpdate,this.premultiplyAlpha=e.premultiplyAlpha,this.flipY=e.flipY,this.unpackAlignment=e.unpackAlignment,this.colorSpace=e.colorSpace,this.renderTarget=e.renderTarget,this.isRenderTargetTexture=e.isRenderTargetTexture,this.isPMREMTexture=e.isPMREMTexture,this.isArrayTexture=e.isArrayTexture,this.userData=JSON.parse(JSON.stringify(e.userData)),this.needsUpdate=!0,this}setValues(e){for(const t in e){const n=e[t];if(n===void 0){Ge(`Texture.setValues(): parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Ge(`Texture.setValues(): property '${t}' does not exist.`);continue}s&&n&&s.isVector2&&n.isVector2||s&&n&&s.isVector3&&n.isVector3||s&&n&&s.isMatrix3&&n.isMatrix3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.textures[this.uuid]!==void 0)return e.textures[this.uuid];const n={metadata:{version:4.7,type:"Texture",generator:"Texture.toJSON"},uuid:this.uuid,name:this.name,image:this.source.toJSON(e).uuid,mapping:this.mapping,channel:this.channel,repeat:[this.repeat.x,this.repeat.y],offset:[this.offset.x,this.offset.y],center:[this.center.x,this.center.y],rotation:this.rotation,wrap:[this.wrapS,this.wrapT],format:this.format,internalFormat:this.internalFormat,type:this.type,normalized:this.normalized,colorSpace:this.colorSpace,minFilter:this.minFilter,magFilter:this.magFilter,anisotropy:this.anisotropy,flipY:this.flipY,generateMipmaps:this.generateMipmaps,mipmapsAutoUpdate:this.mipmapsAutoUpdate,premultiplyAlpha:this.premultiplyAlpha,unpackAlignment:this.unpackAlignment};return Object.keys(this.userData).length>0&&(n.userData=this.userData),t||(e.textures[this.uuid]=n),n}dispose(){this.dispatchEvent({type:"dispose"})}transformUv(e){if(this.mapping!==km)return e;if(e.applyMatrix3(this.matrix),e.x<0||e.x>1)switch(this.wrapS){case Zn:e.x=e.x-Math.floor(e.x);break;case On:e.x=e.x<0?0:1;break;case ka:Math.abs(Math.floor(e.x)%2)===1?e.x=Math.ceil(e.x)-e.x:e.x=e.x-Math.floor(e.x);break}if(e.y<0||e.y>1)switch(this.wrapT){case Zn:e.y=e.y-Math.floor(e.y);break;case On:e.y=e.y<0?0:1;break;case ka:Math.abs(Math.floor(e.y)%2)===1?e.y=Math.ceil(e.y)-e.y:e.y=e.y-Math.floor(e.y);break}return this.flipY&&(e.y=1-e.y),e}set needsUpdate(e){e===!0&&(this.version++,this.source.needsUpdate=!0)}set needsPMREMUpdate(e){e===!0&&this.pmremVersion++}}Wt.DEFAULT_IMAGE=null;Wt.DEFAULT_MAPPING=km;Wt.DEFAULT_ANISOTROPY=1;class Lt{static{this.prototype.isVector4=!0}constructor(e=0,t=0,n=0,s=1){this.x=e,this.y=t,this.z=n,this.w=s}get width(){return this.z}set width(e){this.z=e}get height(){return this.w}set height(e){this.w=e}set(e,t,n,s){return this.x=e,this.y=t,this.z=n,this.w=s,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this.w=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setW(e){return this.w=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;case 3:this.w=t;break;default:throw new Error("THREE.Vector4: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;case 3:return this.w;default:throw new Error("THREE.Vector4: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z,this.w)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this.w=e.w!==void 0?e.w:1,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this.w+=e.w,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this.w+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this.w=e.w+t.w,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this.w+=e.w*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this.w-=e.w,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this.w-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this.w=e.w-t.w,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this.w*=e.w,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this.w*=e,this}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,r=this.w,a=e.elements;return this.x=a[0]*t+a[4]*n+a[8]*s+a[12]*r,this.y=a[1]*t+a[5]*n+a[9]*s+a[13]*r,this.z=a[2]*t+a[6]*n+a[10]*s+a[14]*r,this.w=a[3]*t+a[7]*n+a[11]*s+a[15]*r,this}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this.w/=e.w,this}divideScalar(e){return this.multiplyScalar(1/e)}setAxisAngleFromQuaternion(e){this.w=2*Math.acos(e.w);const t=Math.sqrt(1-e.w*e.w);return t<1e-4?(this.x=1,this.y=0,this.z=0):(this.x=e.x/t,this.y=e.y/t,this.z=e.z/t),this}setAxisAngleFromRotationMatrix(e){let t,n,s,r;const l=e.elements,c=l[0],h=l[4],u=l[8],d=l[1],f=l[5],m=l[9],b=l[2],g=l[6],p=l[10];if(Math.abs(h-d)<.01&&Math.abs(u-b)<.01&&Math.abs(m-g)<.01){if(Math.abs(h+d)<.1&&Math.abs(u+b)<.1&&Math.abs(m+g)<.1&&Math.abs(c+f+p-3)<.1)return this.set(1,0,0,0),this;t=Math.PI;const y=(c+1)/2,v=(f+1)/2,M=(p+1)/2,w=(h+d)/4,_=(u+b)/4,S=(m+g)/4;return y>v&&y>M?y<.01?(n=0,s=.707106781,r=.707106781):(n=Math.sqrt(y),s=w/n,r=_/n):v>M?v<.01?(n=.707106781,s=0,r=.707106781):(s=Math.sqrt(v),n=w/s,r=S/s):M<.01?(n=.707106781,s=.707106781,r=0):(r=Math.sqrt(M),n=_/r,s=S/r),this.set(n,s,r,t),this}let x=Math.sqrt((g-m)*(g-m)+(u-b)*(u-b)+(d-h)*(d-h));return Math.abs(x)<.001&&(x=1),this.x=(g-m)/x,this.y=(u-b)/x,this.z=(d-h)/x,this.w=Math.acos((c+f+p-1)/2),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this.w=t[15],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this.w=Math.min(this.w,e.w),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this.w=Math.max(this.w,e.w),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this.z=it(this.z,e.z,t.z),this.w=it(this.w,e.w,t.w),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this.z=it(this.z,e,t),this.w=it(this.w,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this.w=Math.floor(this.w),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this.w=Math.ceil(this.w),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this.w=Math.round(this.w),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this.w=Math.trunc(this.w),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this.w=-this.w,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z+this.w*e.w}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)+Math.abs(this.w)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this.w+=(e.w-this.w)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this.w=e.w+(t.w-e.w)*n,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z&&e.w===this.w}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this.w=e[t+3],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e[t+3]=this.w,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this.w=e.getW(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this.w=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z,yield this.w}}class ov extends ps{constructor(e=1,t=1,n={}){super(),n=Object.assign({generateMipmaps:!1,internalFormat:null,minFilter:Bt,depthBuffer:!0,stencilBuffer:!1,resolveColorBuffer:!0,resolveDepthBuffer:!0,resolveStencilBuffer:!0,storeMultisampledColorBuffer:!0,storeMultisampledDepthBuffer:!0,storeMultisampledStencilBuffer:!0,depthTexture:null,samples:0,count:1,depth:1,multiview:!1,useArrayDepthTexture:!1},n),this.isRenderTarget=!0,this.width=e,this.height=t,this.depth=n.depth,this.scissor=new Lt(0,0,e,t),this.scissorTest=!1,this.viewport=new Lt(0,0,e,t),this.textures=[];const s=n.count;for(let r=0;r<s;r++)this.textures[r]=new Wt({width:e,height:t,depth:n.depth}),this.textures[r].isRenderTargetTexture=!0,this.textures[r].renderTarget=this;this._setTextureOptions(n),this.depthBuffer=n.depthBuffer,this.stencilBuffer=n.stencilBuffer,this.resolveColorBuffer=n.resolveColorBuffer,this.resolveDepthBuffer=n.resolveDepthBuffer,this.resolveStencilBuffer=n.resolveStencilBuffer,this.storeMultisampledColorBuffer=n.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=n.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=n.storeMultisampledStencilBuffer,this._depthTexture=null,this.depthTexture=n.depthTexture,this.samples=n.samples,this.multiview=n.multiview,this.useArrayDepthTexture=n.useArrayDepthTexture}_setTextureOptions(e={}){const t={minFilter:Bt,generateMipmaps:!1,flipY:!1,internalFormat:null};e.mapping!==void 0&&(t.mapping=e.mapping),e.wrapS!==void 0&&(t.wrapS=e.wrapS),e.wrapT!==void 0&&(t.wrapT=e.wrapT),e.wrapR!==void 0&&(t.wrapR=e.wrapR),e.magFilter!==void 0&&(t.magFilter=e.magFilter),e.minFilter!==void 0&&(t.minFilter=e.minFilter),e.format!==void 0&&(t.format=e.format),e.type!==void 0&&(t.type=e.type),e.anisotropy!==void 0&&(t.anisotropy=e.anisotropy),e.colorSpace!==void 0&&(t.colorSpace=e.colorSpace),e.flipY!==void 0&&(t.flipY=e.flipY),e.generateMipmaps!==void 0&&(t.generateMipmaps=e.generateMipmaps),e.mipmapsAutoUpdate!==void 0&&(t.mipmapsAutoUpdate=e.mipmapsAutoUpdate),e.internalFormat!==void 0&&(t.internalFormat=e.internalFormat);for(let n=0;n<this.textures.length;n++)this.textures[n].setValues(t)}get texture(){return this.textures[0]}set texture(e){this.textures[0]=e}set depthTexture(e){this._depthTexture!==null&&this._depthTexture.renderTarget===this&&(this._depthTexture.renderTarget=null),e!==null&&e.renderTarget===null&&(e.renderTarget=this),this._depthTexture=e}get depthTexture(){return this._depthTexture}setSize(e,t,n=1){if(this.width!==e||this.height!==t||this.depth!==n){this.width=e,this.height=t,this.depth=n;for(let s=0,r=this.textures.length;s<r;s++)this.textures[s].image.width=e,this.textures[s].image.height=t,this.textures[s].image.depth=n,this.textures[s].isData3DTexture!==!0&&(this.textures[s].isArrayTexture=this.textures[s].image.depth>1);this.dispose()}this.viewport.set(0,0,e,t),this.scissor.set(0,0,e,t)}clone(){return new this.constructor().copy(this)}copy(e){this.width=e.width,this.height=e.height,this.depth=e.depth,this.scissor.copy(e.scissor),this.scissorTest=e.scissorTest,this.viewport.copy(e.viewport),this.textures.length=0;for(let t=0,n=e.textures.length;t<n;t++){this.textures[t]=e.textures[t].clone(),this.textures[t].isRenderTargetTexture=!0,this.textures[t].renderTarget=this;const s=Object.assign({},e.textures[t].image);this.textures[t].source=new Wu(s)}if(this.depthBuffer=e.depthBuffer,this.stencilBuffer=e.stencilBuffer,this.resolveColorBuffer=e.resolveColorBuffer,this.resolveDepthBuffer=e.resolveDepthBuffer,this.resolveStencilBuffer=e.resolveStencilBuffer,this.storeMultisampledColorBuffer=e.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=e.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=e.storeMultisampledStencilBuffer,e.depthTexture!==null)if(e.depthTexture.renderTarget===e){const t=e.depthTexture.clone();t.renderTarget=null,this.depthTexture=t}else this.depthTexture=e.depthTexture;else this.depthTexture=null;return this.samples=e.samples,this.multiview=e.multiview,this.useArrayDepthTexture=e.useArrayDepthTexture,this}dispose(){this.dispatchEvent({type:"dispose"})}}class yn extends ov{constructor(e=1,t=1,n={}){super(e,t,n),this.isWebGLRenderTarget=!0}}class Qm extends Wt{constructor(e=null,t=1,n=1,s=1){super(null),this.isDataArrayTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=zt,this.minFilter=zt,this.wrapR=On,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1,this.layerUpdates=new Set}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}addLayerUpdate(e){this.layerUpdates.add(e)}clearLayerUpdates(){this.layerUpdates.clear()}}class lv extends Wt{constructor(e=null,t=1,n=1,s=1){super(null),this.isData3DTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=zt,this.minFilter=zt,this.wrapR=On,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}}class Ye{static{this.prototype.isMatrix4=!0}constructor(e,t,n,s,r,a,o,l,c,h,u,d,f,m,b,g){this.elements=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],e!==void 0&&this.set(e,t,n,s,r,a,o,l,c,h,u,d,f,m,b,g)}set(e,t,n,s,r,a,o,l,c,h,u,d,f,m,b,g){const p=this.elements;return p[0]=e,p[4]=t,p[8]=n,p[12]=s,p[1]=r,p[5]=a,p[9]=o,p[13]=l,p[2]=c,p[6]=h,p[10]=u,p[14]=d,p[3]=f,p[7]=m,p[11]=b,p[15]=g,this}identity(){return this.set(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1),this}clone(){return new Ye().fromArray(this.elements)}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],t[9]=n[9],t[10]=n[10],t[11]=n[11],t[12]=n[12],t[13]=n[13],t[14]=n[14],t[15]=n[15],this}copyPosition(e){const t=this.elements,n=e.elements;return t[12]=n[12],t[13]=n[13],t[14]=n[14],this}setFromMatrix3(e){const t=e.elements;return this.set(t[0],t[3],t[6],0,t[1],t[4],t[7],0,t[2],t[5],t[8],0,0,0,0,1),this}extractBasis(e,t,n){return this.determinantAffine()===0?(e.set(1,0,0),t.set(0,1,0),n.set(0,0,1),this):(e.setFromMatrixColumn(this,0),t.setFromMatrixColumn(this,1),n.setFromMatrixColumn(this,2),this)}makeBasis(e,t,n){return this.set(e.x,t.x,n.x,0,e.y,t.y,n.y,0,e.z,t.z,n.z,0,0,0,0,1),this}extractRotation(e){if(e.determinantAffine()===0)return this.identity();const t=this.elements,n=e.elements,s=1/qs.setFromMatrixColumn(e,0).length(),r=1/qs.setFromMatrixColumn(e,1).length(),a=1/qs.setFromMatrixColumn(e,2).length();return t[0]=n[0]*s,t[1]=n[1]*s,t[2]=n[2]*s,t[3]=0,t[4]=n[4]*r,t[5]=n[5]*r,t[6]=n[6]*r,t[7]=0,t[8]=n[8]*a,t[9]=n[9]*a,t[10]=n[10]*a,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromEuler(e){const t=this.elements,n=e.x,s=e.y,r=e.z,a=Math.cos(n),o=Math.sin(n),l=Math.cos(s),c=Math.sin(s),h=Math.cos(r),u=Math.sin(r);if(e.order==="XYZ"){const d=a*h,f=a*u,m=o*h,b=o*u;t[0]=l*h,t[4]=-l*u,t[8]=c,t[1]=f+m*c,t[5]=d-b*c,t[9]=-o*l,t[2]=b-d*c,t[6]=m+f*c,t[10]=a*l}else if(e.order==="YXZ"){const d=l*h,f=l*u,m=c*h,b=c*u;t[0]=d+b*o,t[4]=m*o-f,t[8]=a*c,t[1]=a*u,t[5]=a*h,t[9]=-o,t[2]=f*o-m,t[6]=b+d*o,t[10]=a*l}else if(e.order==="ZXY"){const d=l*h,f=l*u,m=c*h,b=c*u;t[0]=d-b*o,t[4]=-a*u,t[8]=m+f*o,t[1]=f+m*o,t[5]=a*h,t[9]=b-d*o,t[2]=-a*c,t[6]=o,t[10]=a*l}else if(e.order==="ZYX"){const d=a*h,f=a*u,m=o*h,b=o*u;t[0]=l*h,t[4]=m*c-f,t[8]=d*c+b,t[1]=l*u,t[5]=b*c+d,t[9]=f*c-m,t[2]=-c,t[6]=o*l,t[10]=a*l}else if(e.order==="YZX"){const d=a*l,f=a*c,m=o*l,b=o*c;t[0]=l*h,t[4]=b-d*u,t[8]=m*u+f,t[1]=u,t[5]=a*h,t[9]=-o*h,t[2]=-c*h,t[6]=f*u+m,t[10]=d-b*u}else if(e.order==="XZY"){const d=a*l,f=a*c,m=o*l,b=o*c;t[0]=l*h,t[4]=-u,t[8]=c*h,t[1]=d*u+b,t[5]=a*h,t[9]=f*u-m,t[2]=m*u-f,t[6]=o*h,t[10]=b*u+d}return t[3]=0,t[7]=0,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromQuaternion(e){return this.compose(cv,e,hv)}lookAt(e,t,n){const s=this.elements;return Pn.subVectors(e,t),Pn.lengthSq()===0&&(Pn.z=1),Pn.normalize(),Zi.crossVectors(n,Pn),Zi.lengthSq()===0&&(Math.abs(n.z)===1?Pn.x+=1e-4:Pn.z+=1e-4,Pn.normalize(),Zi.crossVectors(n,Pn)),Zi.normalize(),lo.crossVectors(Pn,Zi),s[0]=Zi.x,s[4]=lo.x,s[8]=Pn.x,s[1]=Zi.y,s[5]=lo.y,s[9]=Pn.y,s[2]=Zi.z,s[6]=lo.z,s[10]=Pn.z,this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,r=this.elements,a=n[0],o=n[4],l=n[8],c=n[12],h=n[1],u=n[5],d=n[9],f=n[13],m=n[2],b=n[6],g=n[10],p=n[14],x=n[3],y=n[7],v=n[11],M=n[15],w=s[0],_=s[4],S=s[8],L=s[12],A=s[1],R=s[5],N=s[9],I=s[13],C=s[2],U=s[6],B=s[10],H=s[14],J=s[3],G=s[7],j=s[11],Y=s[15];return r[0]=a*w+o*A+l*C+c*J,r[4]=a*_+o*R+l*U+c*G,r[8]=a*S+o*N+l*B+c*j,r[12]=a*L+o*I+l*H+c*Y,r[1]=h*w+u*A+d*C+f*J,r[5]=h*_+u*R+d*U+f*G,r[9]=h*S+u*N+d*B+f*j,r[13]=h*L+u*I+d*H+f*Y,r[2]=m*w+b*A+g*C+p*J,r[6]=m*_+b*R+g*U+p*G,r[10]=m*S+b*N+g*B+p*j,r[14]=m*L+b*I+g*H+p*Y,r[3]=x*w+y*A+v*C+M*J,r[7]=x*_+y*R+v*U+M*G,r[11]=x*S+y*N+v*B+M*j,r[15]=x*L+y*I+v*H+M*Y,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[4]*=e,t[8]*=e,t[12]*=e,t[1]*=e,t[5]*=e,t[9]*=e,t[13]*=e,t[2]*=e,t[6]*=e,t[10]*=e,t[14]*=e,t[3]*=e,t[7]*=e,t[11]*=e,t[15]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[4],s=e[8],r=e[12],a=e[1],o=e[5],l=e[9],c=e[13],h=e[2],u=e[6],d=e[10],f=e[14],m=e[3],b=e[7],g=e[11],p=e[15],x=l*f-c*d,y=o*f-c*u,v=o*d-l*u,M=a*f-c*h,w=a*d-l*h,_=a*u-o*h;return t*(b*x-g*y+p*v)-n*(m*x-g*M+p*w)+s*(m*y-b*M+p*_)-r*(m*v-b*w+g*_)}determinantAffine(){const e=this.elements,t=e[0],n=e[4],s=e[8],r=e[1],a=e[5],o=e[9],l=e[2],c=e[6],h=e[10];return t*(a*h-o*c)-n*(r*h-o*l)+s*(r*c-a*l)}transpose(){const e=this.elements;let t;return t=e[1],e[1]=e[4],e[4]=t,t=e[2],e[2]=e[8],e[8]=t,t=e[6],e[6]=e[9],e[9]=t,t=e[3],e[3]=e[12],e[12]=t,t=e[7],e[7]=e[13],e[13]=t,t=e[11],e[11]=e[14],e[14]=t,this}setPosition(e,t,n){const s=this.elements;return e.isVector3?(s[12]=e.x,s[13]=e.y,s[14]=e.z):(s[12]=e,s[13]=t,s[14]=n),this}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],r=e[3],a=e[4],o=e[5],l=e[6],c=e[7],h=e[8],u=e[9],d=e[10],f=e[11],m=e[12],b=e[13],g=e[14],p=e[15],x=t*o-n*a,y=t*l-s*a,v=t*c-r*a,M=n*l-s*o,w=n*c-r*o,_=s*c-r*l,S=h*b-u*m,L=h*g-d*m,A=h*p-f*m,R=u*g-d*b,N=u*p-f*b,I=d*p-f*g,C=x*I-y*N+v*R+M*A-w*L+_*S;if(C===0)return this.set(0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0);const U=1/C;return e[0]=(o*I-l*N+c*R)*U,e[1]=(s*N-n*I-r*R)*U,e[2]=(b*_-g*w+p*M)*U,e[3]=(d*w-u*_-f*M)*U,e[4]=(l*A-a*I-c*L)*U,e[5]=(t*I-s*A+r*L)*U,e[6]=(g*v-m*_-p*y)*U,e[7]=(h*_-d*v+f*y)*U,e[8]=(a*N-o*A+c*S)*U,e[9]=(n*A-t*N-r*S)*U,e[10]=(m*w-b*v+p*x)*U,e[11]=(u*v-h*w-f*x)*U,e[12]=(o*L-a*R-l*S)*U,e[13]=(t*R-n*L+s*S)*U,e[14]=(b*y-m*M-g*x)*U,e[15]=(h*M-u*y+d*x)*U,this}scale(e){const t=this.elements,n=e.x,s=e.y,r=e.z;return t[0]*=n,t[4]*=s,t[8]*=r,t[1]*=n,t[5]*=s,t[9]*=r,t[2]*=n,t[6]*=s,t[10]*=r,t[3]*=n,t[7]*=s,t[11]*=r,this}getMaxScaleOnAxis(){const e=this.elements,t=e[0]*e[0]+e[1]*e[1]+e[2]*e[2],n=e[4]*e[4]+e[5]*e[5]+e[6]*e[6],s=e[8]*e[8]+e[9]*e[9]+e[10]*e[10];return Math.sqrt(Math.max(t,n,s))}makeTranslation(e,t,n){return e.isVector3?this.set(1,0,0,e.x,0,1,0,e.y,0,0,1,e.z,0,0,0,1):this.set(1,0,0,e,0,1,0,t,0,0,1,n,0,0,0,1),this}makeRotationX(e){const t=Math.cos(e),n=Math.sin(e);return this.set(1,0,0,0,0,t,-n,0,0,n,t,0,0,0,0,1),this}makeRotationY(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,0,n,0,0,1,0,0,-n,0,t,0,0,0,0,1),this}makeRotationZ(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,0,n,t,0,0,0,0,1,0,0,0,0,1),this}makeRotationAxis(e,t){const n=Math.cos(t),s=Math.sin(t),r=1-n,a=e.x,o=e.y,l=e.z,c=r*a,h=r*o;return this.set(c*a+n,c*o-s*l,c*l+s*o,0,c*o+s*l,h*o+n,h*l-s*a,0,c*l-s*o,h*l+s*a,r*l*l+n,0,0,0,0,1),this}makeScale(e,t,n){return this.set(e,0,0,0,0,t,0,0,0,0,n,0,0,0,0,1),this}makeShear(e,t,n,s,r,a){return this.set(1,n,r,0,e,1,a,0,t,s,1,0,0,0,0,1),this}compose(e,t,n){const s=this.elements,r=t._x,a=t._y,o=t._z,l=t._w,c=r+r,h=a+a,u=o+o,d=r*c,f=r*h,m=r*u,b=a*h,g=a*u,p=o*u,x=l*c,y=l*h,v=l*u,M=n.x,w=n.y,_=n.z;return s[0]=(1-(b+p))*M,s[1]=(f+v)*M,s[2]=(m-y)*M,s[3]=0,s[4]=(f-v)*w,s[5]=(1-(d+p))*w,s[6]=(g+x)*w,s[7]=0,s[8]=(m+y)*_,s[9]=(g-x)*_,s[10]=(1-(d+b))*_,s[11]=0,s[12]=e.x,s[13]=e.y,s[14]=e.z,s[15]=1,this}decompose(e,t,n){const s=this.elements;e.x=s[12],e.y=s[13],e.z=s[14];const r=this.determinantAffine();if(r===0)return n.set(1,1,1),t.identity(),this;let a=qs.set(s[0],s[1],s[2]).length();const o=qs.set(s[4],s[5],s[6]).length(),l=qs.set(s[8],s[9],s[10]).length();r<0&&(a=-a),ti.copy(this);const c=1/a,h=1/o,u=1/l;return ti.elements[0]*=c,ti.elements[1]*=c,ti.elements[2]*=c,ti.elements[4]*=h,ti.elements[5]*=h,ti.elements[6]*=h,ti.elements[8]*=u,ti.elements[9]*=u,ti.elements[10]*=u,t.setFromRotationMatrix(ti),n.x=a,n.y=o,n.z=l,this}makePerspective(e,t,n,s,r,a,o=ai,l=!1){const c=this.elements,h=2*r/(t-e),u=2*r/(n-s),d=(t+e)/(t-e),f=(n+s)/(n-s);let m,b;if(l)m=r/(a-r),b=a*r/(a-r);else if(o===ai)m=-(a+r)/(a-r),b=-2*a*r/(a-r);else if(o===Ha)m=-a/(a-r),b=-a*r/(a-r);else throw new Error("THREE.Matrix4.makePerspective(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=d,c[12]=0,c[1]=0,c[5]=u,c[9]=f,c[13]=0,c[2]=0,c[6]=0,c[10]=m,c[14]=b,c[3]=0,c[7]=0,c[11]=-1,c[15]=0,this}makeOrthographic(e,t,n,s,r,a,o=ai,l=!1){const c=this.elements,h=2/(t-e),u=2/(n-s),d=-(t+e)/(t-e),f=-(n+s)/(n-s);let m,b;if(l)m=1/(a-r),b=a/(a-r);else if(o===ai)m=-2/(a-r),b=-(a+r)/(a-r);else if(o===Ha)m=-1/(a-r),b=-r/(a-r);else throw new Error("THREE.Matrix4.makeOrthographic(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=0,c[12]=d,c[1]=0,c[5]=u,c[9]=0,c[13]=f,c[2]=0,c[6]=0,c[10]=m,c[14]=b,c[3]=0,c[7]=0,c[11]=0,c[15]=1,this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<16;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<16;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e[t+9]=n[9],e[t+10]=n[10],e[t+11]=n[11],e[t+12]=n[12],e[t+13]=n[13],e[t+14]=n[14],e[t+15]=n[15],e}}const qs=new D,ti=new Ye,cv=new D(0,0,0),hv=new D(1,1,1),Zi=new D,lo=new D,Pn=new D,rf=new Ye,af=new Qn;class ds{constructor(e=0,t=0,n=0,s=ds.DEFAULT_ORDER){this.isEuler=!0,this._x=e,this._y=t,this._z=n,this._order=s}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get order(){return this._order}set order(e){this._order=e,this._onChangeCallback()}set(e,t,n,s=this._order){return this._x=e,this._y=t,this._z=n,this._order=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._order)}copy(e){return this._x=e._x,this._y=e._y,this._z=e._z,this._order=e._order,this._onChangeCallback(),this}setFromRotationMatrix(e,t=this._order,n=!0){const s=e.elements,r=s[0],a=s[4],o=s[8],l=s[1],c=s[5],h=s[9],u=s[2],d=s[6],f=s[10];switch(t){case"XYZ":this._y=Math.asin(it(o,-1,1)),Math.abs(o)<.9999999?(this._x=Math.atan2(-h,f),this._z=Math.atan2(-a,r)):(this._x=Math.atan2(d,c),this._z=0);break;case"YXZ":this._x=Math.asin(-it(h,-1,1)),Math.abs(h)<.9999999?(this._y=Math.atan2(o,f),this._z=Math.atan2(l,c)):(this._y=Math.atan2(-u,r),this._z=0);break;case"ZXY":this._x=Math.asin(it(d,-1,1)),Math.abs(d)<.9999999?(this._y=Math.atan2(-u,f),this._z=Math.atan2(-a,c)):(this._y=0,this._z=Math.atan2(l,r));break;case"ZYX":this._y=Math.asin(-it(u,-1,1)),Math.abs(u)<.9999999?(this._x=Math.atan2(d,f),this._z=Math.atan2(l,r)):(this._x=0,this._z=Math.atan2(-a,c));break;case"YZX":this._z=Math.asin(it(l,-1,1)),Math.abs(l)<.9999999?(this._x=Math.atan2(-h,c),this._y=Math.atan2(-u,r)):(this._x=0,this._y=Math.atan2(o,f));break;case"XZY":this._z=Math.asin(-it(a,-1,1)),Math.abs(a)<.9999999?(this._x=Math.atan2(d,c),this._y=Math.atan2(o,r)):(this._x=Math.atan2(-h,f),this._y=0);break;default:Ge("Euler: .setFromRotationMatrix() encountered an unknown order: "+t)}return this._order=t,n===!0&&this._onChangeCallback(),this}setFromQuaternion(e,t,n){return rf.makeRotationFromQuaternion(e),this.setFromRotationMatrix(rf,t,n)}setFromVector3(e,t=this._order){return this.set(e.x,e.y,e.z,t)}reorder(e){return af.setFromEuler(this),this.setFromQuaternion(af,e)}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._order===this._order}fromArray(e){return this._x=e[0],this._y=e[1],this._z=e[2],e[3]!==void 0&&(this._order=e[3]),this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._order,e}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._order}}ds.DEFAULT_ORDER="XYZ";class qu{constructor(){this.mask=1}set(e){this.mask=(1<<e|0)>>>0}enable(e){this.mask|=1<<e|0}enableAll(){this.mask=-1}toggle(e){this.mask^=1<<e|0}disable(e){this.mask&=~(1<<e|0)}disableAll(){this.mask=0}test(e){return(this.mask&e.mask)!==0}isEnabled(e){return(this.mask&(1<<e|0))!==0}}let uv=0;const of=new D,Xs=new Qn,Ci=new Ye,co=new D,jr=new D,dv=new D,fv=new Qn,lf=new D(1,0,0),cf=new D(0,1,0),hf=new D(0,0,1),uf={type:"added"},pv={type:"removed"},js={type:"childadded",child:null},mc={type:"childremoved",child:null};class Ct extends ps{constructor(){super(),this.isObject3D=!0,Object.defineProperty(this,"id",{value:uv++}),this.uuid=ci(),this.name="",this.type="Object3D",this.parent=null,this.children=[],this.up=Ct.DEFAULT_UP.clone();const e=new D,t=new ds,n=new Qn,s=new D(1,1,1);function r(){n.setFromEuler(t,!1)}function a(){t.setFromQuaternion(n,void 0,!1)}t._onChange(r),n._onChange(a),Object.defineProperties(this,{position:{configurable:!0,enumerable:!0,value:e},rotation:{configurable:!0,enumerable:!0,value:t},quaternion:{configurable:!0,enumerable:!0,value:n},scale:{configurable:!0,enumerable:!0,value:s},modelViewMatrix:{value:new Ye},normalMatrix:{value:new nt}}),this.matrix=new Ye,this.matrixWorld=new Ye,this.matrixAutoUpdate=Ct.DEFAULT_MATRIX_AUTO_UPDATE,this.matrixWorldAutoUpdate=Ct.DEFAULT_MATRIX_WORLD_AUTO_UPDATE,this.matrixWorldNeedsUpdate=!1,this.layers=new qu,this.visible=!0,this.castShadow=!1,this.receiveShadow=!1,this.frustumCulled=!0,this.renderOrder=0,this.animations=[],this.customDepthMaterial=void 0,this.customDistanceMaterial=void 0,this.static=!1,this.userData={},this.pivot=null}onBeforeShadow(){}onAfterShadow(){}onBeforeRender(){}onAfterRender(){}applyMatrix4(e){this.matrixAutoUpdate&&this.updateMatrix(),this.matrix.premultiply(e),this.matrix.decompose(this.position,this.quaternion,this.scale),this.pivot!==null&&this.position.copy(this.pivot).applyMatrix4(this.matrix).sub(this.pivot)}applyQuaternion(e){return this.quaternion.premultiply(e),this}setRotationFromAxisAngle(e,t){this.quaternion.setFromAxisAngle(e,t)}setRotationFromEuler(e){this.quaternion.setFromEuler(e,!0)}setRotationFromMatrix(e){this.quaternion.setFromRotationMatrix(e)}setRotationFromQuaternion(e){this.quaternion.copy(e)}rotateOnAxis(e,t){return Xs.setFromAxisAngle(e,t),this.quaternion.multiply(Xs),this}rotateOnWorldAxis(e,t){return Xs.setFromAxisAngle(e,t),this.quaternion.premultiply(Xs),this}rotateX(e){return this.rotateOnAxis(lf,e)}rotateY(e){return this.rotateOnAxis(cf,e)}rotateZ(e){return this.rotateOnAxis(hf,e)}translateOnAxis(e,t){return of.copy(e).applyQuaternion(this.quaternion),this.position.add(of.multiplyScalar(t)),this}translateX(e){return this.translateOnAxis(lf,e)}translateY(e){return this.translateOnAxis(cf,e)}translateZ(e){return this.translateOnAxis(hf,e)}localToWorld(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(this.matrixWorld)}worldToLocal(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(Ci.copy(this.matrixWorld).invert())}lookAt(e,t,n){e.isVector3?co.copy(e):co.set(e,t,n);const s=this.parent;this.updateWorldMatrix(!0,!1),jr.setFromMatrixPosition(this.matrixWorld),this.isCamera||this.isLight?Ci.lookAt(jr,co,this.up):Ci.lookAt(co,jr,this.up),this.quaternion.setFromRotationMatrix(Ci),s&&(Ci.extractRotation(s.matrixWorld),Xs.setFromRotationMatrix(Ci),this.quaternion.premultiply(Xs.invert()))}add(e){if(arguments.length>1){for(let t=0;t<arguments.length;t++)this.add(arguments[t]);return this}return e===this?(Ke("Object3D.add: object can't be added as a child of itself.",e),this):(e&&e.isObject3D?(e.removeFromParent(),e.parent=this,this.children.push(e),e.dispatchEvent(uf),js.child=e,this.dispatchEvent(js),js.child=null):Ke("Object3D.add: object not an instance of THREE.Object3D.",e),this)}remove(e){if(arguments.length>1){for(let n=0;n<arguments.length;n++)this.remove(arguments[n]);return this}const t=this.children.indexOf(e);return t!==-1&&(e.parent=null,this.children.splice(t,1),e.dispatchEvent(pv),mc.child=e,this.dispatchEvent(mc),mc.child=null),this}removeFromParent(){const e=this.parent;return e!==null&&e.remove(this),this}clear(){return this.remove(...this.children)}attach(e){return this.updateWorldMatrix(!0,!1),Ci.copy(this.matrixWorld).invert(),e.parent!==null&&(e.parent.updateWorldMatrix(!0,!1),Ci.multiply(e.parent.matrixWorld)),e.applyMatrix4(Ci),e.removeFromParent(),e.parent=this,this.children.push(e),e.updateWorldMatrix(!1,!0),e.dispatchEvent(uf),js.child=e,this.dispatchEvent(js),js.child=null,this}getObjectById(e){return this.getObjectByProperty("id",e)}getObjectByName(e){return this.getObjectByProperty("name",e)}getObjectByProperty(e,t){if(this[e]===t)return this;for(let n=0,s=this.children.length;n<s;n++){const a=this.children[n].getObjectByProperty(e,t);if(a!==void 0)return a}}getObjectsByProperty(e,t,n=[]){this[e]===t&&n.push(this);const s=this.children;for(let r=0,a=s.length;r<a;r++)s[r].getObjectsByProperty(e,t,n);return n}getWorldPosition(e){return this.updateWorldMatrix(!0,!1),e.setFromMatrixPosition(this.matrixWorld)}getWorldQuaternion(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(jr,e,dv),e}getWorldScale(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(jr,fv,e),e}getWorldDirection(e){this.updateWorldMatrix(!0,!1);const t=this.matrixWorld.elements;return e.set(t[8],t[9],t[10]).normalize()}raycast(){}intersectsFrustum(){return!0}traverse(e){e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverse(e)}traverseVisible(e){if(this.visible===!1)return;e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverseVisible(e)}traverseAncestors(e){const t=this.parent;t!==null&&(e(t),t.traverseAncestors(e))}updateMatrix(){this.matrix.compose(this.position,this.quaternion,this.scale);const e=this.pivot;if(e!==null){const t=e.x,n=e.y,s=e.z,r=this.matrix.elements;r[12]+=t-r[0]*t-r[4]*n-r[8]*s,r[13]+=n-r[1]*t-r[5]*n-r[9]*s,r[14]+=s-r[2]*t-r[6]*n-r[10]*s}this.matrixWorldNeedsUpdate=!0}updateMatrixWorld(e){this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||e)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,e=!0);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].updateMatrixWorld(e)}updateWorldMatrix(e,t,n=!1){const s=this.parent;if(e===!0&&s!==null&&s.updateWorldMatrix(!0,!1),this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||n)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,n=!0),t===!0){const r=this.children;for(let a=0,o=r.length;a<o;a++)r[a].updateWorldMatrix(!1,!0,n)}}toJSON(e){const t=e===void 0||typeof e=="string",n={};t&&(e={geometries:{},materials:{},textures:{},images:{},shapes:{},skeletons:{},animations:{},nodes:{}},n.metadata={version:4.7,type:"Object",generator:"Object3D.toJSON"});const s={};s.uuid=this.uuid,s.type=this.type,s.name=this.name,s.castShadow=this.castShadow,s.receiveShadow=this.receiveShadow,s.visible=this.visible,s.frustumCulled=this.frustumCulled,s.renderOrder=this.renderOrder,s.static=this.static,s.matrixAutoUpdate=this.matrixAutoUpdate,Object.keys(this.userData).length>0&&(s.userData=this.userData),s.layers=this.layers.mask,s.matrix=this.matrix.toArray(),s.up=this.up.toArray(),this.pivot!==null&&(s.pivot=this.pivot.toArray()),this.morphTargetDictionary!==void 0&&(s.morphTargetDictionary=Object.assign({},this.morphTargetDictionary)),this.morphTargetInfluences!==void 0&&(s.morphTargetInfluences=this.morphTargetInfluences.slice()),this.isInstancedMesh&&(s.type="InstancedMesh",s.count=this.count,s.instanceMatrix=this.instanceMatrix.toJSON(),this.instanceColor!==null&&(s.instanceColor=this.instanceColor.toJSON())),this.isBatchedMesh&&(s.type="BatchedMesh",s.perObjectFrustumCulled=this.perObjectFrustumCulled,s.sortObjects=this.sortObjects,s.drawRanges=this._drawRanges,s.reservedRanges=this._reservedRanges,s.geometryInfo=this._geometryInfo.map(o=>({...o,boundingBox:o.boundingBox?o.boundingBox.toJSON():void 0,boundingSphere:o.boundingSphere?o.boundingSphere.toJSON():void 0})),s.instanceInfo=this._instanceInfo.map(o=>({...o})),s.availableInstanceIds=this._availableInstanceIds.slice(),s.availableGeometryIds=this._availableGeometryIds.slice(),s.nextIndexStart=this._nextIndexStart,s.nextVertexStart=this._nextVertexStart,s.geometryCount=this._geometryCount,s.maxInstanceCount=this._maxInstanceCount,s.maxVertexCount=this._maxVertexCount,s.maxIndexCount=this._maxIndexCount,s.geometryInitialized=this._geometryInitialized,s.matricesTexture=this._matricesTexture.toJSON(e),s.indirectTexture=this._indirectTexture.toJSON(e),this._colorsTexture!==null&&(s.colorsTexture=this._colorsTexture.toJSON(e)),this.boundingSphere!==null&&(s.boundingSphere=this.boundingSphere.toJSON()),this.boundingBox!==null&&(s.boundingBox=this.boundingBox.toJSON()));function r(o,l){return o[l.uuid]===void 0&&(o[l.uuid]=l.toJSON(e)),l.uuid}if(this.isScene)this.background&&(this.background.isColor?s.background=this.background.toJSON():this.background.isTexture&&(s.background=this.background.toJSON(e).uuid)),this.environment&&this.environment.isTexture&&this.environment.isRenderTargetTexture!==!0&&(s.environment=this.environment.toJSON(e).uuid);else if(this.isMesh||this.isLine||this.isPoints){s.geometry=r(e.geometries,this.geometry);const o=this.geometry.parameters;if(o!==void 0&&o.shapes!==void 0){const l=o.shapes;if(Array.isArray(l))for(let c=0,h=l.length;c<h;c++){const u=l[c];r(e.shapes,u)}else r(e.shapes,l)}}if(this.isSkinnedMesh&&(s.bindMode=this.bindMode,s.bindMatrix=this.bindMatrix.toArray(),this.skeleton!==void 0&&(r(e.skeletons,this.skeleton),s.skeleton=this.skeleton.uuid)),this.material!==void 0)if(Array.isArray(this.material)){const o=[];for(let l=0,c=this.material.length;l<c;l++)o.push(r(e.materials,this.material[l]));s.material=o}else s.material=r(e.materials,this.material);if(this.children.length>0){s.children=[];for(let o=0;o<this.children.length;o++)s.children.push(this.children[o].toJSON(e).object)}if(this.animations.length>0){s.animations=[];for(let o=0;o<this.animations.length;o++){const l=this.animations[o];s.animations.push(r(e.animations,l))}}if(t){const o=a(e.geometries),l=a(e.materials),c=a(e.textures),h=a(e.images),u=a(e.shapes),d=a(e.skeletons),f=a(e.animations),m=a(e.nodes);o.length>0&&(n.geometries=o),l.length>0&&(n.materials=l),c.length>0&&(n.textures=c),h.length>0&&(n.images=h),u.length>0&&(n.shapes=u),d.length>0&&(n.skeletons=d),f.length>0&&(n.animations=f),m.length>0&&(n.nodes=m)}return n.object=s,n;function a(o){const l=[];for(const c in o){const h=o[c];delete h.metadata,l.push(h)}return l}}clone(e){return new this.constructor().copy(this,e)}copy(e,t=!0){if(this.name=e.name,this.up.copy(e.up),this.position.copy(e.position),this.rotation.order=e.rotation.order,this.quaternion.copy(e.quaternion),this.scale.copy(e.scale),this.pivot=e.pivot!==null?e.pivot.clone():null,this.matrix.copy(e.matrix),this.matrixWorld.copy(e.matrixWorld),this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrixWorldAutoUpdate=e.matrixWorldAutoUpdate,this.matrixWorldNeedsUpdate=e.matrixWorldNeedsUpdate,this.layers.mask=e.layers.mask,this.visible=e.visible,this.castShadow=e.castShadow,this.receiveShadow=e.receiveShadow,this.frustumCulled=e.frustumCulled,this.renderOrder=e.renderOrder,this.static=e.static,this.animations=e.animations.slice(),this.userData=JSON.parse(JSON.stringify(e.userData)),t===!0)for(let n=0;n<e.children.length;n++){const s=e.children[n];this.add(s.clone())}return this}dispose(){this.dispatchEvent({type:"dispose"})}}Ct.DEFAULT_UP=new D(0,1,0);Ct.DEFAULT_MATRIX_AUTO_UPDATE=!0;Ct.DEFAULT_MATRIX_WORLD_AUTO_UPDATE=!0;class Kn extends Ct{constructor(){super(),this.isGroup=!0,this.type="Group"}}const mv={type:"move"};class gc{constructor(){this._targetRay=null,this._grip=null,this._hand=null}getHandSpace(){return this._hand===null&&(this._hand=new Kn,this._hand.matrixAutoUpdate=!1,this._hand.visible=!1,this._hand.joints={},this._hand.inputState={pinching:!1}),this._hand}getTargetRaySpace(){return this._targetRay===null&&(this._targetRay=new Kn,this._targetRay.matrixAutoUpdate=!1,this._targetRay.visible=!1,this._targetRay.hasLinearVelocity=!1,this._targetRay.linearVelocity=new D,this._targetRay.hasAngularVelocity=!1,this._targetRay.angularVelocity=new D),this._targetRay}getGripSpace(){return this._grip===null&&(this._grip=new Kn,this._grip.matrixAutoUpdate=!1,this._grip.visible=!1,this._grip.hasLinearVelocity=!1,this._grip.linearVelocity=new D,this._grip.hasAngularVelocity=!1,this._grip.angularVelocity=new D,this._grip.eventsEnabled=!1),this._grip}dispatchEvent(e){return this._targetRay!==null&&this._targetRay.dispatchEvent(e),this._grip!==null&&this._grip.dispatchEvent(e),this._hand!==null&&this._hand.dispatchEvent(e),this}connect(e){if(e&&e.hand){const t=this._hand;if(t)for(const n of e.hand.values())this._getHandJoint(t,n)}return this.dispatchEvent({type:"connected",data:e}),this}disconnect(e){return this.dispatchEvent({type:"disconnected",data:e}),this._targetRay!==null&&(this._targetRay.visible=!1),this._grip!==null&&(this._grip.visible=!1),this._hand!==null&&(this._hand.visible=!1),this}update(e,t,n){let s=null,r=null,a=null;const o=this._targetRay,l=this._grip,c=this._hand;if(e&&t.session.visibilityState!=="visible-blurred"){if(c&&e.hand){a=!0;for(const b of e.hand.values()){const g=t.getJointPose(b,n),p=this._getHandJoint(c,b);g!==null&&(p.matrix.fromArray(g.transform.matrix),p.matrix.decompose(p.position,p.quaternion,p.scale),p.matrixWorldNeedsUpdate=!0,p.jointRadius=g.radius),p.visible=g!==null}const h=c.joints["index-finger-tip"],u=c.joints["thumb-tip"],d=h.position.distanceTo(u.position),f=.02,m=.005;c.inputState.pinching&&d>f+m?(c.inputState.pinching=!1,this.dispatchEvent({type:"pinchend",handedness:e.handedness,target:this})):!c.inputState.pinching&&d<=f-m&&(c.inputState.pinching=!0,this.dispatchEvent({type:"pinchstart",handedness:e.handedness,target:this}))}else l!==null&&e.gripSpace&&(r=t.getPose(e.gripSpace,n),r!==null&&(l.matrix.fromArray(r.transform.matrix),l.matrix.decompose(l.position,l.quaternion,l.scale),l.matrixWorldNeedsUpdate=!0,r.linearVelocity?(l.hasLinearVelocity=!0,l.linearVelocity.copy(r.linearVelocity)):l.hasLinearVelocity=!1,r.angularVelocity?(l.hasAngularVelocity=!0,l.angularVelocity.copy(r.angularVelocity)):l.hasAngularVelocity=!1,l.eventsEnabled&&l.dispatchEvent({type:"gripUpdated",data:e,target:this})));o!==null&&(s=t.getPose(e.targetRaySpace,n),s===null&&r!==null&&(s=r),s!==null&&(o.matrix.fromArray(s.transform.matrix),o.matrix.decompose(o.position,o.quaternion,o.scale),o.matrixWorldNeedsUpdate=!0,s.linearVelocity?(o.hasLinearVelocity=!0,o.linearVelocity.copy(s.linearVelocity)):o.hasLinearVelocity=!1,s.angularVelocity?(o.hasAngularVelocity=!0,o.angularVelocity.copy(s.angularVelocity)):o.hasAngularVelocity=!1,this.dispatchEvent(mv)))}return o!==null&&(o.visible=s!==null),l!==null&&(l.visible=r!==null),c!==null&&(c.visible=a!==null),this}_getHandJoint(e,t){if(e.joints[t.jointName]===void 0){const n=new Kn;n.matrixAutoUpdate=!1,n.visible=!1,e.joints[t.jointName]=n,e.add(n)}return e.joints[t.jointName]}}const e0={aliceblue:15792383,antiquewhite:16444375,aqua:65535,aquamarine:8388564,azure:15794175,beige:16119260,bisque:16770244,black:0,blanchedalmond:16772045,blue:255,blueviolet:9055202,brown:10824234,burlywood:14596231,cadetblue:6266528,chartreuse:8388352,chocolate:13789470,coral:16744272,cornflowerblue:6591981,cornsilk:16775388,crimson:14423100,cyan:65535,darkblue:139,darkcyan:35723,darkgoldenrod:12092939,darkgray:11119017,darkgreen:25600,darkgrey:11119017,darkkhaki:12433259,darkmagenta:9109643,darkolivegreen:5597999,darkorange:16747520,darkorchid:10040012,darkred:9109504,darksalmon:15308410,darkseagreen:9419919,darkslateblue:4734347,darkslategray:3100495,darkslategrey:3100495,darkturquoise:52945,darkviolet:9699539,deeppink:16716947,deepskyblue:49151,dimgray:6908265,dimgrey:6908265,dodgerblue:2003199,firebrick:11674146,floralwhite:16775920,forestgreen:2263842,fuchsia:16711935,gainsboro:14474460,ghostwhite:16316671,gold:16766720,goldenrod:14329120,gray:8421504,green:32768,greenyellow:11403055,grey:8421504,honeydew:15794160,hotpink:16738740,indianred:13458524,indigo:4915330,ivory:16777200,khaki:15787660,lavender:15132410,lavenderblush:16773365,lawngreen:8190976,lemonchiffon:16775885,lightblue:11393254,lightcoral:15761536,lightcyan:14745599,lightgoldenrodyellow:16448210,lightgray:13882323,lightgreen:9498256,lightgrey:13882323,lightpink:16758465,lightsalmon:16752762,lightseagreen:2142890,lightskyblue:8900346,lightslategray:7833753,lightslategrey:7833753,lightsteelblue:11584734,lightyellow:16777184,lime:65280,limegreen:3329330,linen:16445670,magenta:16711935,maroon:8388608,mediumaquamarine:6737322,mediumblue:205,mediumorchid:12211667,mediumpurple:9662683,mediumseagreen:3978097,mediumslateblue:8087790,mediumspringgreen:64154,mediumturquoise:4772300,mediumvioletred:13047173,midnightblue:1644912,mintcream:16121850,mistyrose:16770273,moccasin:16770229,navajowhite:16768685,navy:128,oldlace:16643558,olive:8421376,olivedrab:7048739,orange:16753920,orangered:16729344,orchid:14315734,palegoldenrod:15657130,palegreen:10025880,paleturquoise:11529966,palevioletred:14381203,papayawhip:16773077,peachpuff:16767673,peru:13468991,pink:16761035,plum:14524637,powderblue:11591910,purple:8388736,rebeccapurple:6697881,red:16711680,rosybrown:12357519,royalblue:4286945,saddlebrown:9127187,salmon:16416882,sandybrown:16032864,seagreen:3050327,seashell:16774638,sienna:10506797,silver:12632256,skyblue:8900331,slateblue:6970061,slategray:7372944,slategrey:7372944,snow:16775930,springgreen:65407,steelblue:4620980,tan:13808780,teal:32896,thistle:14204888,tomato:16737095,turquoise:4251856,violet:15631086,wheat:16113331,white:16777215,whitesmoke:16119285,yellow:16776960,yellowgreen:10145074},Qi={h:0,s:0,l:0},ho={h:0,s:0,l:0};function bc(i,e,t){return t<0&&(t+=1),t>1&&(t-=1),t<1/6?i+(e-i)*6*t:t<1/2?e:t<2/3?i+(e-i)*6*(2/3-t):i}class Be{constructor(e,t,n){return this.isColor=!0,this.r=1,this.g=1,this.b=1,this.set(e,t,n)}set(e,t,n){if(t===void 0&&n===void 0){const s=e;s&&s.isColor?this.copy(s):typeof s=="number"?this.setHex(s):typeof s=="string"&&this.setStyle(s)}else this.setRGB(e,t,n);return this}setScalar(e){return this.r=e,this.g=e,this.b=e,this}setHex(e,t=Ot){return e=Math.floor(e),this.r=(e>>16&255)/255,this.g=(e>>8&255)/255,this.b=(e&255)/255,ut.colorSpaceToWorking(this,t),this}setRGB(e,t,n,s=ut.workingColorSpace){return this.r=e,this.g=t,this.b=n,ut.colorSpaceToWorking(this,s),this}setHSL(e,t,n,s=ut.workingColorSpace){if(e=Gu(e,1),t=it(t,0,1),n=it(n,0,1),t===0)this.r=this.g=this.b=n;else{const r=n<=.5?n*(1+t):n+t-n*t,a=2*n-r;this.r=bc(a,r,e+1/3),this.g=bc(a,r,e),this.b=bc(a,r,e-1/3)}return ut.colorSpaceToWorking(this,s),this}setStyle(e,t=Ot){function n(r){r!==void 0&&parseFloat(r)<1&&Ge("Color: Alpha component of "+e+" will be ignored.")}let s;if(s=/^(\w+)\(([^\)]*)\)/.exec(e)){let r;const a=s[1],o=s[2];switch(a){case"rgb":case"rgba":if(r=/^\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(r[4]),this.setRGB(Math.min(255,parseInt(r[1],10))/255,Math.min(255,parseInt(r[2],10))/255,Math.min(255,parseInt(r[3],10))/255,t);if(r=/^\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(r[4]),this.setRGB(Math.min(100,parseFloat(r[1]))/100,Math.min(100,parseFloat(r[2]))/100,Math.min(100,parseFloat(r[3]))/100,t);break;case"hsl":case"hsla":if(r=/^\s*([+-]?(?:\d+(?:\.\d+)?|\.\d+))\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(r[4]),this.setHSL(parseFloat(r[1])/360,parseFloat(r[2])/100,parseFloat(r[3])/100,t);break;default:Ge("Color: Unknown color model "+e)}}else if(s=/^\#([A-Fa-f\d]+)$/.exec(e)){const r=s[1],a=r.length;if(a===3)return this.setRGB(parseInt(r.charAt(0),16)/15,parseInt(r.charAt(1),16)/15,parseInt(r.charAt(2),16)/15,t);if(a===6)return this.setHex(parseInt(r,16),t);Ge("Color: Invalid hex color "+e)}else if(e&&e.length>0)return this.setColorName(e,t);return this}setColorName(e,t=Ot){const n=e0[e.toLowerCase()];return n!==void 0?this.setHex(n,t):Ge("Color: Unknown color "+e),this}clone(){return new this.constructor(this.r,this.g,this.b)}copy(e){return this.r=e.r,this.g=e.g,this.b=e.b,this}copySRGBToLinear(e){return this.r=$i(e.r),this.g=$i(e.g),this.b=$i(e.b),this}copyLinearToSRGB(e){return this.r=wr(e.r),this.g=wr(e.g),this.b=wr(e.b),this}convertSRGBToLinear(){return this.copySRGBToLinear(this),this}convertLinearToSRGB(){return this.copyLinearToSRGB(this),this}getHex(e=Ot){return ut.workingToColorSpace(un.copy(this),e),Math.round(it(un.r*255,0,255))*65536+Math.round(it(un.g*255,0,255))*256+Math.round(it(un.b*255,0,255))}getHexString(e=Ot){return("000000"+this.getHex(e).toString(16)).slice(-6)}getHSL(e,t=ut.workingColorSpace){ut.workingToColorSpace(un.copy(this),t);const n=un.r,s=un.g,r=un.b,a=Math.max(n,s,r),o=Math.min(n,s,r);let l,c;const h=(o+a)/2;if(o===a)l=0,c=0;else{const u=a-o;switch(c=h<=.5?u/(a+o):u/(2-a-o),a){case n:l=(s-r)/u+(s<r?6:0);break;case s:l=(r-n)/u+2;break;case r:l=(n-s)/u+4;break}l/=6}return e.h=l,e.s=c,e.l=h,e}getRGB(e,t=ut.workingColorSpace){return ut.workingToColorSpace(un.copy(this),t),e.r=un.r,e.g=un.g,e.b=un.b,e}getStyle(e=Ot){ut.workingToColorSpace(un.copy(this),e);const t=un.r,n=un.g,s=un.b;return e!==Ot?`color(${e} ${t.toFixed(3)} ${n.toFixed(3)} ${s.toFixed(3)})`:`rgb(${Math.round(t*255)},${Math.round(n*255)},${Math.round(s*255)})`}offsetHSL(e,t,n){return this.getHSL(Qi),this.setHSL(Qi.h+e,Qi.s+t,Qi.l+n)}add(e){return this.r+=e.r,this.g+=e.g,this.b+=e.b,this}addColors(e,t){return this.r=e.r+t.r,this.g=e.g+t.g,this.b=e.b+t.b,this}addScalar(e){return this.r+=e,this.g+=e,this.b+=e,this}sub(e){return this.r=Math.max(0,this.r-e.r),this.g=Math.max(0,this.g-e.g),this.b=Math.max(0,this.b-e.b),this}multiply(e){return this.r*=e.r,this.g*=e.g,this.b*=e.b,this}multiplyScalar(e){return this.r*=e,this.g*=e,this.b*=e,this}lerp(e,t){return this.r+=(e.r-this.r)*t,this.g+=(e.g-this.g)*t,this.b+=(e.b-this.b)*t,this}lerpColors(e,t,n){return this.r=e.r+(t.r-e.r)*n,this.g=e.g+(t.g-e.g)*n,this.b=e.b+(t.b-e.b)*n,this}lerpHSL(e,t){this.getHSL(Qi),e.getHSL(ho);const n=Aa(Qi.h,ho.h,t),s=Aa(Qi.s,ho.s,t),r=Aa(Qi.l,ho.l,t);return this.setHSL(n,s,r),this}setFromVector3(e){return this.r=e.x,this.g=e.y,this.b=e.z,this}applyMatrix3(e){const t=this.r,n=this.g,s=this.b,r=e.elements;return this.r=r[0]*t+r[3]*n+r[6]*s,this.g=r[1]*t+r[4]*n+r[7]*s,this.b=r[2]*t+r[5]*n+r[8]*s,this}equals(e){return e.r===this.r&&e.g===this.g&&e.b===this.b}fromArray(e,t=0){return this.r=e[t],this.g=e[t+1],this.b=e[t+2],this}toArray(e=[],t=0){return e[t]=this.r,e[t+1]=this.g,e[t+2]=this.b,e}fromBufferAttribute(e,t){return this.r=e.getX(t),this.g=e.getY(t),this.b=e.getZ(t),this}toJSON(){return this.getHex()}*[Symbol.iterator](){yield this.r,yield this.g,yield this.b}}const un=new Be;Be.NAMES=e0;class Xu{constructor(e,t=25e-5){this.isFogExp2=!0,this.name="",this.color=new Be(e),this.density=t}clone(){return new Xu(this.color,this.density)}toJSON(){return{type:"FogExp2",name:this.name,color:this.color.getHex(),density:this.density}}}class ju{constructor(e,t=1,n=1e3){this.isFog=!0,this.name="",this.color=new Be(e),this.near=t,this.far=n}clone(){return new ju(this.color,this.near,this.far)}toJSON(){return{type:"Fog",name:this.name,color:this.color.getHex(),near:this.near,far:this.far}}}class gv extends Ct{constructor(){super(),this.isScene=!0,this.type="Scene",this.background=null,this.environment=null,this.fog=null,this.backgroundBlurriness=0,this.backgroundIntensity=1,this.backgroundRotation=new ds,this.environmentIntensity=1,this.environmentRotation=new ds,this.overrideMaterial=null,typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}copy(e,t){return super.copy(e,t),this.background=e.background!==null?e.background.clone():null,this.environment=e.environment!==null?e.environment.clone():null,this.fog=e.fog!==null?e.fog.clone():null,this.backgroundBlurriness=e.backgroundBlurriness,this.backgroundIntensity=e.backgroundIntensity,this.backgroundRotation.copy(e.backgroundRotation),this.environmentIntensity=e.environmentIntensity,this.environmentRotation.copy(e.environmentRotation),this.overrideMaterial=e.overrideMaterial!==null?e.overrideMaterial.clone():null,this.matrixAutoUpdate=e.matrixAutoUpdate,this}toJSON(e){const t=super.toJSON(e);return this.fog!==null&&(t.object.fog=this.fog.toJSON()),t.object.backgroundBlurriness=this.backgroundBlurriness,t.object.backgroundIntensity=this.backgroundIntensity,t.object.backgroundRotation=this.backgroundRotation.toArray(),t.object.environmentIntensity=this.environmentIntensity,t.object.environmentRotation=this.environmentRotation.toArray(),t}}const ni=new D,Pi=new D,vc=new D,Li=new D,Ks=new D,$s=new D,df=new D,_c=new D,xc=new D,yc=new D,Sc=new Lt,Mc=new Lt,wc=new Lt;class Wn{constructor(e=new D,t=new D,n=new D){this.a=e,this.b=t,this.c=n}static getNormal(e,t,n,s){s.subVectors(n,t),ni.subVectors(e,t),s.cross(ni);const r=s.lengthSq();return r>0?s.multiplyScalar(1/Math.sqrt(r)):s.set(0,0,0)}static getBarycoord(e,t,n,s,r){ni.subVectors(s,t),Pi.subVectors(n,t),vc.subVectors(e,t);const a=ni.dot(ni),o=ni.dot(Pi),l=ni.dot(vc),c=Pi.dot(Pi),h=Pi.dot(vc),u=a*c-o*o;if(u===0)return r.set(0,0,0),null;const d=1/u,f=(c*l-o*h)*d,m=(a*h-o*l)*d;return r.set(1-f-m,m,f)}static containsPoint(e,t,n,s){return this.getBarycoord(e,t,n,s,Li)===null?!1:Li.x>=0&&Li.y>=0&&Li.x+Li.y<=1}static getInterpolation(e,t,n,s,r,a,o,l){return this.getBarycoord(e,t,n,s,Li)===null?(l.x=0,l.y=0,"z"in l&&(l.z=0),"w"in l&&(l.w=0),null):(l.setScalar(0),l.addScaledVector(r,Li.x),l.addScaledVector(a,Li.y),l.addScaledVector(o,Li.z),l)}static getInterpolatedAttribute(e,t,n,s,r,a){return Sc.setScalar(0),Mc.setScalar(0),wc.setScalar(0),Sc.fromBufferAttribute(e,t),Mc.fromBufferAttribute(e,n),wc.fromBufferAttribute(e,s),a.setScalar(0),a.addScaledVector(Sc,r.x),a.addScaledVector(Mc,r.y),a.addScaledVector(wc,r.z),a}static isFrontFacing(e,t,n,s){return ni.subVectors(n,t),Pi.subVectors(e,t),ni.cross(Pi).dot(s)<0}set(e,t,n){return this.a.copy(e),this.b.copy(t),this.c.copy(n),this}setFromPointsAndIndices(e,t,n,s){return this.a.copy(e[t]),this.b.copy(e[n]),this.c.copy(e[s]),this}setFromAttributeAndIndices(e,t,n,s){return this.a.fromBufferAttribute(e,t),this.b.fromBufferAttribute(e,n),this.c.fromBufferAttribute(e,s),this}clone(){return new this.constructor().copy(this)}copy(e){return this.a.copy(e.a),this.b.copy(e.b),this.c.copy(e.c),this}getArea(){return ni.subVectors(this.c,this.b),Pi.subVectors(this.a,this.b),ni.cross(Pi).length()*.5}getMidpoint(e){return e.addVectors(this.a,this.b).add(this.c).multiplyScalar(1/3)}getNormal(e){return Wn.getNormal(this.a,this.b,this.c,e)}getPlane(e){return e.setFromCoplanarPoints(this.a,this.b,this.c)}getBarycoord(e,t){return Wn.getBarycoord(e,this.a,this.b,this.c,t)}getInterpolation(e,t,n,s,r){return Wn.getInterpolation(e,this.a,this.b,this.c,t,n,s,r)}containsPoint(e){return Wn.containsPoint(e,this.a,this.b,this.c)}isFrontFacing(e){return Wn.isFrontFacing(this.a,this.b,this.c,e)}intersectsBox(e){return e.intersectsTriangle(this)}closestPointToPoint(e,t){const n=this.a,s=this.b,r=this.c;let a,o;Ks.subVectors(s,n),$s.subVectors(r,n),_c.subVectors(e,n);const l=Ks.dot(_c),c=$s.dot(_c);if(l<=0&&c<=0)return t.copy(n);xc.subVectors(e,s);const h=Ks.dot(xc),u=$s.dot(xc);if(h>=0&&u<=h)return t.copy(s);const d=l*u-h*c;if(d<=0&&l>=0&&h<=0&&l-h>0)return a=l/(l-h),t.copy(n).addScaledVector(Ks,a);yc.subVectors(e,r);const f=Ks.dot(yc),m=$s.dot(yc);if(m>=0&&f<=m)return t.copy(r);const b=f*c-l*m;if(b<=0&&c>=0&&m<=0)return o=c/(c-m),t.copy(n).addScaledVector($s,o);const g=h*m-f*u;if(g<=0&&u-h>=0&&f-m>=0)return df.subVectors(r,s),o=(u-h)/(u-h+(f-m)),t.copy(s).addScaledVector(df,o);const p=1/(g+b+d);return a=b*p,o=d*p,t.copy(n).addScaledVector(Ks,a).addScaledVector($s,o)}equals(e){return e.a.equals(this.a)&&e.b.equals(this.b)&&e.c.equals(this.c)}}class Bn{constructor(e=new D(1/0,1/0,1/0),t=new D(-1/0,-1/0,-1/0)){this.isBox3=!0,this.min=e,this.max=t}set(e,t){return this.min.copy(e),this.max.copy(t),this}setFromArray(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t+=3)this.expandByPoint(ii.fromArray(e,t));return this}setFromBufferAttribute(e){this.makeEmpty();for(let t=0,n=e.count;t<n;t++)this.expandByPoint(ii.fromBufferAttribute(e,t));return this}setFromPoints(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t++)this.expandByPoint(e[t]);return this}setFromCenterAndSize(e,t){const n=ii.copy(t).multiplyScalar(.5);return this.min.copy(e).sub(n),this.max.copy(e).add(n),this}setFromObject(e,t=!1){return this.makeEmpty(),this.expandByObject(e,t)}clone(){return new this.constructor().copy(this)}copy(e){return this.min.copy(e.min),this.max.copy(e.max),this}makeEmpty(){return this.min.x=this.min.y=this.min.z=1/0,this.max.x=this.max.y=this.max.z=-1/0,this}isEmpty(){return this.max.x<this.min.x||this.max.y<this.min.y||this.max.z<this.min.z}getCenter(e){return this.isEmpty()?e.set(0,0,0):e.addVectors(this.min,this.max).multiplyScalar(.5)}getSize(e){return this.isEmpty()?e.set(0,0,0):e.subVectors(this.max,this.min)}expandByPoint(e){return this.min.min(e),this.max.max(e),this}expandByVector(e){return this.min.sub(e),this.max.add(e),this}expandByScalar(e){return this.min.addScalar(-e),this.max.addScalar(e),this}expandByObject(e,t=!1){e.updateWorldMatrix(!1,!1);const n=e.geometry;if(n!==void 0){const r=n.getAttribute("position");if(t===!0&&r!==void 0&&e.isInstancedMesh!==!0&&e.isBatchedMesh!==!0)for(let a=0,o=r.count;a<o;a++)e.isMesh===!0?e.getVertexPosition(a,ii):ii.fromBufferAttribute(r,a),ii.applyMatrix4(e.matrixWorld),this.expandByPoint(ii);else e.boundingBox!==void 0?(e.boundingBox===null&&e.computeBoundingBox(),uo.copy(e.boundingBox)):(n.boundingBox===null&&n.computeBoundingBox(),uo.copy(n.boundingBox)),uo.applyMatrix4(e.matrixWorld),this.union(uo)}const s=e.children;for(let r=0,a=s.length;r<a;r++)this.expandByObject(s[r],t);return this}containsPoint(e){return e.x>=this.min.x&&e.x<=this.max.x&&e.y>=this.min.y&&e.y<=this.max.y&&e.z>=this.min.z&&e.z<=this.max.z}containsBox(e){return this.min.x<=e.min.x&&e.max.x<=this.max.x&&this.min.y<=e.min.y&&e.max.y<=this.max.y&&this.min.z<=e.min.z&&e.max.z<=this.max.z}getParameter(e,t){return t.set((e.x-this.min.x)/(this.max.x-this.min.x),(e.y-this.min.y)/(this.max.y-this.min.y),(e.z-this.min.z)/(this.max.z-this.min.z))}intersectsBox(e){return e.max.x>=this.min.x&&e.min.x<=this.max.x&&e.max.y>=this.min.y&&e.min.y<=this.max.y&&e.max.z>=this.min.z&&e.min.z<=this.max.z}intersectsSphere(e){return this.clampPoint(e.center,ii),ii.distanceToSquared(e.center)<=e.radius*e.radius}intersectsPlane(e){let t,n;return e.normal.x>0?(t=e.normal.x*this.min.x,n=e.normal.x*this.max.x):(t=e.normal.x*this.max.x,n=e.normal.x*this.min.x),e.normal.y>0?(t+=e.normal.y*this.min.y,n+=e.normal.y*this.max.y):(t+=e.normal.y*this.max.y,n+=e.normal.y*this.min.y),e.normal.z>0?(t+=e.normal.z*this.min.z,n+=e.normal.z*this.max.z):(t+=e.normal.z*this.max.z,n+=e.normal.z*this.min.z),t<=-e.constant&&n>=-e.constant}intersectsTriangle(e){if(this.isEmpty())return!1;this.getCenter(Kr),fo.subVectors(this.max,Kr),Ys.subVectors(e.a,Kr),Js.subVectors(e.b,Kr),Zs.subVectors(e.c,Kr),es.subVectors(Js,Ys),ts.subVectors(Zs,Js),_s.subVectors(Ys,Zs);let t=[0,-es.z,es.y,0,-ts.z,ts.y,0,-_s.z,_s.y,es.z,0,-es.x,ts.z,0,-ts.x,_s.z,0,-_s.x,-es.y,es.x,0,-ts.y,ts.x,0,-_s.y,_s.x,0];return!Tc(t,Ys,Js,Zs,fo)||(t=[1,0,0,0,1,0,0,0,1],!Tc(t,Ys,Js,Zs,fo))?!1:(po.crossVectors(es,ts),t=[po.x,po.y,po.z],Tc(t,Ys,Js,Zs,fo))}clampPoint(e,t){return t.copy(e).clamp(this.min,this.max)}distanceToPoint(e){return this.clampPoint(e,ii).distanceTo(e)}getBoundingSphere(e){return this.isEmpty()?e.makeEmpty():(this.getCenter(e.center),e.radius=this.getSize(ii).length()*.5),e}intersect(e){return this.min.max(e.min),this.max.min(e.max),this.isEmpty()&&this.makeEmpty(),this}union(e){return this.min.min(e.min),this.max.max(e.max),this}applyMatrix4(e){return this.isEmpty()?this:(Di[0].set(this.min.x,this.min.y,this.min.z).applyMatrix4(e),Di[1].set(this.min.x,this.min.y,this.max.z).applyMatrix4(e),Di[2].set(this.min.x,this.max.y,this.min.z).applyMatrix4(e),Di[3].set(this.min.x,this.max.y,this.max.z).applyMatrix4(e),Di[4].set(this.max.x,this.min.y,this.min.z).applyMatrix4(e),Di[5].set(this.max.x,this.min.y,this.max.z).applyMatrix4(e),Di[6].set(this.max.x,this.max.y,this.min.z).applyMatrix4(e),Di[7].set(this.max.x,this.max.y,this.max.z).applyMatrix4(e),this.setFromPoints(Di),this)}translate(e){return this.min.add(e),this.max.add(e),this}equals(e){return e.min.equals(this.min)&&e.max.equals(this.max)}toJSON(){return{min:this.min.toArray(),max:this.max.toArray()}}fromJSON(e){return this.min.fromArray(e.min),this.max.fromArray(e.max),this}}const Di=[new D,new D,new D,new D,new D,new D,new D,new D],ii=new D,uo=new Bn,Ys=new D,Js=new D,Zs=new D,es=new D,ts=new D,_s=new D,Kr=new D,fo=new D,po=new D,xs=new D;function Tc(i,e,t,n,s){for(let r=0,a=i.length-3;r<=a;r+=3){xs.fromArray(i,r);const o=s.x*Math.abs(xs.x)+s.y*Math.abs(xs.y)+s.z*Math.abs(xs.z),l=e.dot(xs),c=t.dot(xs),h=n.dot(xs);if(Math.max(-Math.max(l,c,h),Math.min(l,c,h))>o)return!1}return!0}const Hi=bv();function bv(){const i=new ArrayBuffer(4),e=new Float32Array(i),t=new Uint32Array(i),n=new Uint32Array(512),s=new Uint32Array(512);for(let l=0;l<256;++l){const c=l-127;c<-27?(n[l]=0,n[l|256]=32768,s[l]=24,s[l|256]=24):c<-14?(n[l]=1024>>-c-14,n[l|256]=1024>>-c-14|32768,s[l]=-c-1,s[l|256]=-c-1):c<=15?(n[l]=c+15<<10,n[l|256]=c+15<<10|32768,s[l]=13,s[l|256]=13):c<128?(n[l]=31744,n[l|256]=64512,s[l]=24,s[l|256]=24):(n[l]=31744,n[l|256]=64512,s[l]=13,s[l|256]=13)}const r=new Uint32Array(2048),a=new Uint32Array(64),o=new Uint32Array(64);for(let l=1;l<1024;++l){let c=l<<13,h=0;for(;(c&8388608)===0;)c<<=1,h-=8388608;c&=-8388609,h+=947912704,r[l]=c|h}for(let l=1024;l<2048;++l)r[l]=939524096+(l-1024<<13);for(let l=1;l<31;++l)a[l]=l<<23;a[31]=1199570944,a[32]=2147483648;for(let l=33;l<63;++l)a[l]=2147483648+(l-32<<23);a[63]=3347054592;for(let l=1;l<64;++l)l!==32&&(o[l]=1024);return{floatView:e,uint32View:t,baseTable:n,shiftTable:s,mantissaTable:r,exponentTable:a,offsetTable:o}}function vv(i){Math.abs(i)>65504&&Ge("DataUtils.toHalfFloat(): Value out of range."),i=it(i,-65504,65504),Hi.floatView[0]=i;const e=Hi.uint32View[0],t=e>>23&511;return Hi.baseTable[t]+((e&8388607)>>Hi.shiftTable[t])}function _v(i){const e=i>>10;return Hi.uint32View[0]=Hi.mantissaTable[Hi.offsetTable[e]+(i&1023)]+Hi.exponentTable[e],Hi.floatView[0]}class mo{static toHalfFloat(e){return vv(e)}static fromHalfFloat(e){return _v(e)}}const Vt=new D,go=new re;let xv=0;class Rn extends ps{constructor(e,t,n=!1){if(super(),Array.isArray(e))throw new TypeError("THREE.BufferAttribute: array should be a Typed Array.");this.isBufferAttribute=!0,Object.defineProperty(this,"id",{value:xv++}),this.name="",this.array=e,this.itemSize=t,this.count=e!==void 0?e.length/t:0,this.normalized=n,this.usage=Ym,this.updateRanges=[],this.gpuType=An,this.version=0,this._normalizationScale=e!==void 0?Hl(e):void 0}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.name=e.name,this.array=new e.array.constructor(e.array),this.itemSize=e.itemSize,this.count=e.count,this.normalized=e.normalized,this.usage=e.usage,this.gpuType=e.gpuType,this._normalizationScale=e._normalizationScale,this}copyAt(e,t,n){e*=this.itemSize,n*=t.itemSize;for(let s=0,r=this.itemSize;s<r;s++)this.array[e+s]=t.array[n+s];return this}copyArray(e){return this.array.set(e),this}applyMatrix3(e){if(this.itemSize===2)for(let t=0,n=this.count;t<n;t++)go.fromBufferAttribute(this,t),go.applyMatrix3(e),this.setXY(t,go.x,go.y);else if(this.itemSize===3)for(let t=0,n=this.count;t<n;t++)Vt.fromBufferAttribute(this,t),Vt.applyMatrix3(e),this.setXYZ(t,Vt.x,Vt.y,Vt.z);return this}applyMatrix4(e){for(let t=0,n=this.count;t<n;t++)Vt.fromBufferAttribute(this,t),Vt.applyMatrix4(e),this.setXYZ(t,Vt.x,Vt.y,Vt.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)Vt.fromBufferAttribute(this,t),Vt.applyNormalMatrix(e),this.setXYZ(t,Vt.x,Vt.y,Vt.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)Vt.fromBufferAttribute(this,t),Vt.transformDirection(e),this.setXYZ(t,Vt.x,Vt.y,Vt.z);return this}set(e,t=0){return this.array.set(e,t),this}getComponent(e,t){let n=this.array[e*this.itemSize+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.array[e*this.itemSize+t]=n,this}getX(e){let t=this.array[e*this.itemSize];return this.normalized&&(t=this._denormalize(t)),t}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize]=t,this}getY(e){let t=this.array[e*this.itemSize+1];return this.normalized&&(t=this._denormalize(t)),t}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+1]=t,this}getZ(e){let t=this.array[e*this.itemSize+2];return this.normalized&&(t=this._denormalize(t)),t}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+2]=t,this}getW(e){let t=this.array[e*this.itemSize+3];return this.normalized&&(t=this._denormalize(t)),t}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+3]=t,this}setXY(e,t,n){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.array[e+0]=t,this.array[e+1]=n,this}setXYZ(e,t,n,s){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this}setXYZW(e,t,n,s,r){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),r=this._normalize(r)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this.array[e+3]=r,this}onUpload(e){return this.onUploadCallback=e,this}clone(){return new this.constructor(this.array,this.itemSize).copy(this)}toJSON(){const e={itemSize:this.itemSize,type:this.array.constructor.name,array:Array.from(this.array),normalized:this.normalized};return e.name=this.name,e.usage=this.usage,e.gpuType=this.gpuType,e}dispose(){this.dispatchEvent({type:"dispose"})}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):Hu(e,this.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):Vu(e,this.array)}}class t0 extends Rn{constructor(e,t,n){super(new Uint16Array(e),t,n)}}class n0 extends Rn{constructor(e,t,n){super(new Uint32Array(e),t,n)}}class xt extends Rn{constructor(e,t,n){super(new Float32Array(e),t,n)}}const yv=new Bn,$r=new D,Ec=new D;class Ti{constructor(e=new D,t=-1){this.isSphere=!0,this.center=e,this.radius=t}set(e,t){return this.center.copy(e),this.radius=t,this}setFromPoints(e,t){const n=this.center;t!==void 0?n.copy(t):yv.setFromPoints(e).getCenter(n);let s=0;for(let r=0,a=e.length;r<a;r++)s=Math.max(s,n.distanceToSquared(e[r]));return this.radius=Math.sqrt(s),this}copy(e){return this.center.copy(e.center),this.radius=e.radius,this}isEmpty(){return this.radius<0}makeEmpty(){return this.center.set(0,0,0),this.radius=-1,this}containsPoint(e){return e.distanceToSquared(this.center)<=this.radius*this.radius}distanceToPoint(e){return e.distanceTo(this.center)-this.radius}intersectsSphere(e){const t=this.radius+e.radius;return e.center.distanceToSquared(this.center)<=t*t}intersectsBox(e){return e.intersectsSphere(this)}intersectsPlane(e){return Math.abs(e.distanceToPoint(this.center))<=this.radius}clampPoint(e,t){const n=this.center.distanceToSquared(e);return t.copy(e),n>this.radius*this.radius&&(t.sub(this.center).normalize(),t.multiplyScalar(this.radius).add(this.center)),t}getBoundingBox(e){return this.isEmpty()?(e.makeEmpty(),e):(e.set(this.center,this.center),e.expandByScalar(this.radius),e)}applyMatrix4(e){return this.center.applyMatrix4(e),this.radius=this.radius*e.getMaxScaleOnAxis(),this}translate(e){return this.center.add(e),this}expandByPoint(e){if(this.isEmpty())return this.center.copy(e),this.radius=0,this;$r.subVectors(e,this.center);const t=$r.lengthSq();if(t>this.radius*this.radius){const n=Math.sqrt(t),s=(n-this.radius)*.5;this.center.addScaledVector($r,s/n),this.radius+=s}return this}union(e){return e.isEmpty()?this:this.isEmpty()?(this.copy(e),this):(this.center.equals(e.center)===!0?this.radius=Math.max(this.radius,e.radius):(Ec.subVectors(e.center,this.center).setLength(e.radius),this.expandByPoint($r.copy(e.center).add(Ec)),this.expandByPoint($r.copy(e.center).sub(Ec))),this)}equals(e){return e.center.equals(this.center)&&e.radius===this.radius}clone(){return new this.constructor().copy(this)}toJSON(){return{radius:this.radius,center:this.center.toArray()}}fromJSON(e){return this.radius=e.radius,this.center.fromArray(e.center),this}}let Sv=0;const zn=new Ye,Ac=new Ct,Qs=new D,Ln=new Bn,Yr=new Bn,en=new D;class Gt extends ps{constructor(){super(),this.isBufferGeometry=!0,Object.defineProperty(this,"id",{value:Sv++}),this.uuid=ci(),this.name="",this.type="BufferGeometry",this.index=null,this.indirect=null,this.indirectOffset=0,this.attributes={},this.morphAttributes={},this.morphTargetsRelative=!1,this.groups=[],this.boundingBox=null,this.boundingSphere=null,this.drawRange={start:0,count:1/0},this.userData={},this._transformed=!1}getIndex(){return this.index}setIndex(e){return Array.isArray(e)?this.index=new(Ob(e)?n0:t0)(e,1):this.index=e,this}setIndirect(e,t=0){return this.indirect=e,this.indirectOffset=t,this}getIndirect(){return this.indirect}getAttribute(e){return this.attributes[e]}setAttribute(e,t){return this.attributes[e]=t,this}deleteAttribute(e){return delete this.attributes[e],this}hasAttribute(e){return this.attributes[e]!==void 0}addGroup(e,t,n=0){this.groups.push({start:e,count:t,materialIndex:n})}clearGroups(){this.groups=[]}setDrawRange(e,t){this.drawRange.start=e,this.drawRange.count=t}applyMatrix4(e){const t=this.attributes.position;t!==void 0&&(t.applyMatrix4(e),t.needsUpdate=!0);const n=this.attributes.normal;if(n!==void 0){const r=new nt().getNormalMatrix(e);n.applyNormalMatrix(r),n.needsUpdate=!0}const s=this.attributes.tangent;return s!==void 0&&(s.transformDirection(e),s.needsUpdate=!0),this.boundingBox!==null&&this.computeBoundingBox(),this.boundingSphere!==null&&this.computeBoundingSphere(),this._transformed=!0,this}applyQuaternion(e){return zn.makeRotationFromQuaternion(e),this.applyMatrix4(zn),this}rotateX(e){return zn.makeRotationX(e),this.applyMatrix4(zn),this}rotateY(e){return zn.makeRotationY(e),this.applyMatrix4(zn),this}rotateZ(e){return zn.makeRotationZ(e),this.applyMatrix4(zn),this}translate(e,t,n){return zn.makeTranslation(e,t,n),this.applyMatrix4(zn),this}scale(e,t,n){return zn.makeScale(e,t,n),this.applyMatrix4(zn),this}lookAt(e){return Ac.lookAt(e),Ac.updateMatrix(),this.applyMatrix4(Ac.matrix),this}center(){return this.computeBoundingBox(),this.boundingBox.getCenter(Qs).negate(),this.translate(Qs.x,Qs.y,Qs.z),this}setFromPoints(e){const t=this.getAttribute("position");if(t===void 0){const n=[];for(let s=0,r=e.length;s<r;s++){const a=e[s];n.push(a.x,a.y,a.z||0)}this.setAttribute("position",new xt(n,3))}else{const n=Math.min(e.length,t.count);for(let s=0;s<n;s++){const r=e[s];t.setXYZ(s,r.x,r.y,r.z||0)}e.length>t.count&&Ge("BufferGeometry: Buffer size too small for points data. Use .dispose() and create a new geometry."),t.needsUpdate=!0}return this}computeBoundingBox(){this.boundingBox===null&&(this.boundingBox=new Bn);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){Ke("BufferGeometry.computeBoundingBox(): GLBufferAttribute requires a manual bounding box.",this),this.boundingBox.set(new D(-1/0,-1/0,-1/0),new D(1/0,1/0,1/0));return}if(e!==void 0){if(this.boundingBox.setFromBufferAttribute(e),t)for(let n=0,s=t.length;n<s;n++){const r=t[n];Ln.setFromBufferAttribute(r),this.morphTargetsRelative?(en.addVectors(this.boundingBox.min,Ln.min),this.boundingBox.expandByPoint(en),en.addVectors(this.boundingBox.max,Ln.max),this.boundingBox.expandByPoint(en)):(this.boundingBox.expandByPoint(Ln.min),this.boundingBox.expandByPoint(Ln.max))}}else this.boundingBox.makeEmpty();(isNaN(this.boundingBox.min.x)||isNaN(this.boundingBox.min.y)||isNaN(this.boundingBox.min.z))&&Ke('BufferGeometry.computeBoundingBox(): Computed min/max have NaN values. The "position" attribute is likely to have NaN values.',this)}computeBoundingSphere(){this.boundingSphere===null&&(this.boundingSphere=new Ti);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){Ke("BufferGeometry.computeBoundingSphere(): GLBufferAttribute requires a manual bounding sphere.",this),this.boundingSphere.set(new D,1/0);return}if(e){const n=this.boundingSphere.center;if(Ln.setFromBufferAttribute(e),t)for(let r=0,a=t.length;r<a;r++){const o=t[r];Yr.setFromBufferAttribute(o),this.morphTargetsRelative?(en.addVectors(Ln.min,Yr.min),Ln.expandByPoint(en),en.addVectors(Ln.max,Yr.max),Ln.expandByPoint(en)):(Ln.expandByPoint(Yr.min),Ln.expandByPoint(Yr.max))}Ln.getCenter(n);let s=0;for(let r=0,a=e.count;r<a;r++)en.fromBufferAttribute(e,r),s=Math.max(s,n.distanceToSquared(en));if(t)for(let r=0,a=t.length;r<a;r++){const o=t[r],l=this.morphTargetsRelative;for(let c=0,h=o.count;c<h;c++)en.fromBufferAttribute(o,c),l&&(Qs.fromBufferAttribute(e,c),en.add(Qs)),s=Math.max(s,n.distanceToSquared(en))}this.boundingSphere.radius=Math.sqrt(s),isNaN(this.boundingSphere.radius)&&Ke('BufferGeometry.computeBoundingSphere(): Computed radius is NaN. The "position" attribute is likely to have NaN values.',this)}}computeTangents(){const e=this.index,t=this.attributes;if(e===null||t.position===void 0||t.normal===void 0||t.uv===void 0){Ke("BufferGeometry: .computeTangents() failed. Missing required attributes (index, position, normal or uv)");return}const n=t.position,s=t.normal,r=t.uv;let a=this.getAttribute("tangent");(a===void 0||a.count!==n.count)&&(a=new Rn(new Float32Array(4*n.count),4),this.setAttribute("tangent",a));const o=[],l=[],c=new Uint8Array(n.count);for(let L=0;L<n.count;L++)o[L]=new D,l[L]=new D;const h=new D,u=new D,d=new D,f=new re,m=new re,b=new re,g=new D,p=new D;function x(L,A,R){c[L]=c[A]=c[R]=1,h.fromBufferAttribute(n,L),u.fromBufferAttribute(n,A),d.fromBufferAttribute(n,R),f.fromBufferAttribute(r,L),m.fromBufferAttribute(r,A),b.fromBufferAttribute(r,R),u.sub(h),d.sub(h),m.sub(f),b.sub(f);const N=1/(m.x*b.y-b.x*m.y);isFinite(N)&&(g.copy(u).multiplyScalar(b.y).addScaledVector(d,-m.y).multiplyScalar(N),p.copy(d).multiplyScalar(m.x).addScaledVector(u,-b.x).multiplyScalar(N),o[L].add(g),o[A].add(g),o[R].add(g),l[L].add(p),l[A].add(p),l[R].add(p))}let y=this.groups;y.length===0&&(y=[{start:0,count:e.count}]);for(let L=0,A=y.length;L<A;++L){const R=y[L],N=R.start,I=R.count;for(let C=N,U=N+I;C<U;C+=3)x(e.getX(C+0),e.getX(C+1),e.getX(C+2))}const v=new D,M=new D,w=new D,_=new D;function S(L){w.fromBufferAttribute(s,L),_.copy(w);const A=o[L];v.copy(A),v.sub(w.multiplyScalar(w.dot(A))).normalize(),M.crossVectors(_,A);const N=M.dot(l[L])<0?-1:1;a.setXYZW(L,v.x,v.y,v.z,N)}for(let L=0,A=n.count;L<A;++L)c[L]&&S(L);this._transformed=!0}computeVertexNormals(){const e=this.index,t=this.getAttribute("position");if(t!==void 0){let n=this.getAttribute("normal");if(n===void 0||n.count!==t.count)n=new Rn(new Float32Array(t.count*3),3),this.setAttribute("normal",n);else for(let d=0,f=n.count;d<f;d++)n.setXYZ(d,0,0,0);const s=new D,r=new D,a=new D,o=new D,l=new D,c=new D,h=new D,u=new D;if(e)for(let d=0,f=e.count;d<f;d+=3){const m=e.getX(d+0),b=e.getX(d+1),g=e.getX(d+2);s.fromBufferAttribute(t,m),r.fromBufferAttribute(t,b),a.fromBufferAttribute(t,g),h.subVectors(a,r),u.subVectors(s,r),h.cross(u),o.fromBufferAttribute(n,m),l.fromBufferAttribute(n,b),c.fromBufferAttribute(n,g),o.add(h),l.add(h),c.add(h),n.setXYZ(m,o.x,o.y,o.z),n.setXYZ(b,l.x,l.y,l.z),n.setXYZ(g,c.x,c.y,c.z)}else for(let d=0,f=t.count;d<f;d+=3)s.fromBufferAttribute(t,d+0),r.fromBufferAttribute(t,d+1),a.fromBufferAttribute(t,d+2),h.subVectors(a,r),u.subVectors(s,r),h.cross(u),n.setXYZ(d+0,h.x,h.y,h.z),n.setXYZ(d+1,h.x,h.y,h.z),n.setXYZ(d+2,h.x,h.y,h.z);this.normalizeNormals(),n.needsUpdate=!0}}normalizeNormals(){const e=this.attributes.normal;for(let t=0,n=e.count;t<n;t++)en.fromBufferAttribute(e,t),en.normalize(),e.setXYZ(t,en.x,en.y,en.z)}toNonIndexed(){function e(o,l){const c=o.array,h=o.itemSize,u=o.normalized,d=new c.constructor(l.length*h);let f=0,m=0;for(let b=0,g=l.length;b<g;b++){o.isInterleavedBufferAttribute?f=l[b]*o.data.stride+o.offset:f=l[b]*h;for(let p=0;p<h;p++)d[m++]=c[f++]}return new Rn(d,h,u)}if(this.index===null)return Ge("BufferGeometry.toNonIndexed(): BufferGeometry is already non-indexed."),this;const t=new Gt,n=this.index.array,s=this.attributes;for(const o in s){const l=s[o],c=e(l,n);t.setAttribute(o,c)}const r=this.morphAttributes;for(const o in r){const l=[],c=r[o];for(let h=0,u=c.length;h<u;h++){const d=c[h],f=e(d,n);l.push(f)}t.morphAttributes[o]=l}t.morphTargetsRelative=this.morphTargetsRelative;const a=this.groups;for(let o=0,l=a.length;o<l;o++){const c=a[o];t.addGroup(c.start,c.count,c.materialIndex)}return t}toJSON(){const e={metadata:{version:4.7,type:"BufferGeometry",generator:"BufferGeometry.toJSON"}};if(e.uuid=this.uuid,e.type=this.parameters!==void 0&&this._transformed===!0?"BufferGeometry":this.type,e.name=this.name,Object.keys(this.userData).length>0&&(e.userData=this.userData),this.parameters!==void 0&&this._transformed!==!0){const l=this.parameters;for(const c in l)l[c]!==void 0&&(e[c]=l[c]);return e}e.data={attributes:{}};const t=this.index;t!==null&&(e.data.index={type:t.array.constructor.name,array:Array.prototype.slice.call(t.array)});const n=this.attributes;for(const l in n){const c=n[l];e.data.attributes[l]=c.toJSON(e.data)}const s={};let r=!1;for(const l in this.morphAttributes){const c=this.morphAttributes[l],h=[];for(let u=0,d=c.length;u<d;u++){const f=c[u];h.push(f.toJSON(e.data))}h.length>0&&(s[l]=h,r=!0)}r&&(e.data.morphAttributes=s,e.data.morphTargetsRelative=this.morphTargetsRelative);const a=this.groups;a.length>0&&(e.data.groups=JSON.parse(JSON.stringify(a)));const o=this.boundingSphere;return o!==null&&(e.data.boundingSphere=o.toJSON()),e}clone(){return new this.constructor().copy(this)}copy(e){this.index=null,this.attributes={},this.morphAttributes={},this.groups=[],this.boundingBox=null,this.boundingSphere=null;const t={};this.name=e.name;const n=e.index;n!==null&&this.setIndex(n.clone());const s=e.attributes;for(const c in s){const h=s[c];this.setAttribute(c,h.clone(t))}const r=e.morphAttributes;for(const c in r){const h=[],u=r[c];for(let d=0,f=u.length;d<f;d++)h.push(u[d].clone(t));this.morphAttributes[c]=h}this.morphTargetsRelative=e.morphTargetsRelative;const a=e.groups;for(let c=0,h=a.length;c<h;c++){const u=a[c];this.addGroup(u.start,u.count,u.materialIndex)}const o=e.boundingBox;o!==null&&(this.boundingBox=o.clone());const l=e.boundingSphere;return l!==null&&(this.boundingSphere=l.clone()),this.drawRange.start=e.drawRange.start,this.drawRange.count=e.drawRange.count,this.userData=e.userData,this._transformed=e._transformed,this}dispose(){this.dispatchEvent({type:"dispose"})}}class i0{constructor(e,t){this.isInterleavedBuffer=!0,this.array=e,this.stride=t,this.count=e!==void 0?e.length/t:0,this.usage=Ym,this.updateRanges=[],this.version=0,this.uuid=ci()}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.array=new e.array.constructor(e.array),this.count=e.count,this.stride=e.stride,this.usage=e.usage,this}copyAt(e,t,n){e*=this.stride,n*=t.stride;for(let s=0,r=this.stride;s<r;s++)this.array[e+s]=t.array[n+s];return this}set(e,t=0){return this.array.set(e,t),this}clone(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=ff(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=this.array.slice(0).buffer);const n=new this.array.constructor(e.arrayBuffers[t]),s=new this.constructor(n,this.stride);return s.setUsage(this.usage),s}onUpload(e){return this.onUploadCallback=e,this}toJSON(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=ff(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=Array.from(new Uint32Array(this.array.slice(0).buffer)));const n={uuid:this.uuid,buffer:t,type:this.array.constructor.name,stride:this.stride};return n.usage=this.usage,n}}function ff(i){return i.buffer._uuid===void 0&&(i.buffer._uuid=ci()),i.byteOffset===0&&i.byteLength===i.buffer.byteLength?i.buffer._uuid:i.buffer._uuid+":"+i.byteOffset+":"+i.byteLength}const bn=new D;class qa{constructor(e,t,n,s=!1){this.isInterleavedBufferAttribute=!0,this.name="",this.data=e,this.itemSize=t,this.offset=n,this.normalized=s,this._normalizationScale=e!==void 0?Hl(e.array):void 0}get count(){return this.data.count}get array(){return this.data.array}set needsUpdate(e){this.data.needsUpdate=e}applyMatrix4(e){for(let t=0,n=this.data.count;t<n;t++)bn.fromBufferAttribute(this,t),bn.applyMatrix4(e),this.setXYZ(t,bn.x,bn.y,bn.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)bn.fromBufferAttribute(this,t),bn.applyNormalMatrix(e),this.setXYZ(t,bn.x,bn.y,bn.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)bn.fromBufferAttribute(this,t),bn.transformDirection(e),this.setXYZ(t,bn.x,bn.y,bn.z);return this}getComponent(e,t){let n=this.array[e*this.data.stride+this.offset+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.data.array[e*this.data.stride+this.offset+t]=n,this}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset]=t,this}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+1]=t,this}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+2]=t,this}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+3]=t,this}getX(e){let t=this.data.array[e*this.data.stride+this.offset];return this.normalized&&(t=this._denormalize(t)),t}getY(e){let t=this.data.array[e*this.data.stride+this.offset+1];return this.normalized&&(t=this._denormalize(t)),t}getZ(e){let t=this.data.array[e*this.data.stride+this.offset+2];return this.normalized&&(t=this._denormalize(t)),t}getW(e){let t=this.data.array[e*this.data.stride+this.offset+3];return this.normalized&&(t=this._denormalize(t)),t}setXY(e,t,n){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.data.array[e+0]=t,this.data.array[e+1]=n,this}setXYZ(e,t,n,s){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this}setXYZW(e,t,n,s,r){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),r=this._normalize(r)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this.data.array[e+3]=r,this}clone(e){if(e===void 0){wl("InterleavedBufferAttribute.clone(): Cloning an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let r=0;r<this.itemSize;r++)t.push(this.data.array[s+r])}return new Rn(new this.array.constructor(t),this.itemSize,this.normalized)}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.clone(e)),new qa(e.interleavedBuffers[this.data.uuid],this.itemSize,this.offset,this.normalized)}toJSON(e){if(e===void 0){wl("InterleavedBufferAttribute.toJSON(): Serializing an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let r=0;r<this.itemSize;r++)t.push(this.data.array[s+r])}return{itemSize:this.itemSize,type:this.array.constructor.name,array:t,normalized:this.normalized}}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.toJSON(e)),{isInterleavedBufferAttribute:!0,itemSize:this.itemSize,data:this.data.uuid,offset:this.offset,normalized:this.normalized}}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):Hu(e,this.data.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):Vu(e,this.data.array)}}const Rc=new D,Mv=new D,wv=new nt;class Gi{constructor(e=new D(1,0,0),t=0){this.isPlane=!0,this.normal=e,this.constant=t}set(e,t){return this.normal.copy(e),this.constant=t,this}setComponents(e,t,n,s){return this.normal.set(e,t,n),this.constant=s,this}setFromNormalAndCoplanarPoint(e,t){return this.normal.copy(e),this.constant=-t.dot(this.normal),this}setFromCoplanarPoints(e,t,n){const s=Rc.subVectors(n,t).cross(Mv.subVectors(e,t)).normalize();return this.setFromNormalAndCoplanarPoint(s,e),this}copy(e){return this.normal.copy(e.normal),this.constant=e.constant,this}normalize(){const e=1/this.normal.length();return this.normal.multiplyScalar(e),this.constant*=e,this}negate(){return this.constant*=-1,this.normal.negate(),this}distanceToPoint(e){return this.normal.dot(e)+this.constant}distanceToSphere(e){return this.distanceToPoint(e.center)-e.radius}projectPoint(e,t){return t.copy(e).addScaledVector(this.normal,-this.distanceToPoint(e))}intersectLine(e,t,n=!0){const s=e.delta(Rc),r=this.normal.dot(s);if(r===0)return this.distanceToPoint(e.start)===0?t.copy(e.start):null;const a=-(e.start.dot(this.normal)+this.constant)/r;return n===!0&&(a<0||a>1)?null:t.copy(e.start).addScaledVector(s,a)}intersectsLine(e){const t=this.distanceToPoint(e.start),n=this.distanceToPoint(e.end);return t<0&&n>0||n<0&&t>0}intersectsBox(e){return e.intersectsPlane(this)}intersectsSphere(e){return e.intersectsPlane(this)}coplanarPoint(e){return e.copy(this.normal).multiplyScalar(-this.constant)}applyMatrix4(e,t){const n=t||wv.getNormalMatrix(e),s=this.coplanarPoint(Rc).applyMatrix4(e),r=this.normal.applyMatrix3(n).normalize();return this.constant=-s.dot(r),this}translate(e){return this.constant-=e.dot(this.normal),this}equals(e){return e.normal.equals(this.normal)&&e.constant===this.constant}clone(){return new this.constructor().copy(this)}toJSON(){return{normal:this.normal.toArray(),constant:this.constant}}fromJSON(e){return this.normal.fromArray(e.normal),this.constant=e.constant,this}}let Tv=0;class Yn extends ps{constructor(){super(),this.isMaterial=!0,Object.defineProperty(this,"id",{value:Tv++}),this.uuid=ci(),this.name="",this.type="Material",this.blending=wa,this.side=hs,this.vertexColors=!1,this.opacity=1,this.transparent=!1,this.alphaHash=!1,this.blendSrc=Pm,this.blendDst=Lm,this.blendEquation=xi,this.blendSrcAlpha=null,this.blendDstAlpha=null,this.blendEquationAlpha=null,this.blendColor=new Be(0,0,0),this.blendAlpha=0,this.depthFunc=Fa,this.depthTest=!0,this.depthWrite=!0,this.stencilWriteMask=255,this.stencilFunc=Lb,this.stencilRef=0,this.stencilFuncMask=255,this.stencilFail=hc,this.stencilZFail=hc,this.stencilZPass=hc,this.stencilWrite=!1,this.clippingPlanes=null,this.clipIntersection=!1,this.clipShadows=!1,this.shadowSide=null,this.colorWrite=!0,this.precision=null,this.polygonOffset=!1,this.polygonOffsetFactor=0,this.polygonOffsetUnits=0,this.dithering=!1,this.alphaToCoverage=!1,this.premultipliedAlpha=!1,this.forceSinglePass=!1,this.allowOverride=!0,this.visible=!0,this.toneMapped=!0,this.userData={},this.version=0,this._alphaTest=0}get alphaTest(){return this._alphaTest}set alphaTest(e){this._alphaTest>0!=e>0&&this.version++,this._alphaTest=e}onBeforeRender(){}onBeforeCompile(){}customProgramCacheKey(){return this.onBeforeCompile.toString()}setValues(e){if(e!==void 0)for(const t in e){const n=e[t];if(n===void 0){Ge(`Material: parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Ge(`Material: '${t}' is not a property of THREE.${this.type}.`);continue}s&&s.isColor?s.set(n):s&&s.isVector2&&n&&n.isVector2||s&&s.isEuler&&n&&n.isEuler||s&&s.isVector3&&n&&n.isVector3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";t&&(e={textures:{},images:{}});const n={metadata:{version:4.7,type:"Material",generator:"Material.toJSON"}};n.uuid=this.uuid,n.type=this.type,n.blending=this.blending,n.side=this.side,n.shadowSide=this.shadowSide,n.vertexColors=this.vertexColors,n.opacity=this.opacity,n.transparent=this.transparent,n.blendSrc=this.blendSrc,n.blendDst=this.blendDst,n.blendEquation=this.blendEquation,n.blendSrcAlpha=this.blendSrcAlpha,n.blendDstAlpha=this.blendDstAlpha,n.blendEquationAlpha=this.blendEquationAlpha,n.blendColor=this.blendColor.getHex(),n.blendAlpha=this.blendAlpha,n.depthFunc=this.depthFunc,n.depthTest=this.depthTest,n.depthWrite=this.depthWrite,n.colorWrite=this.colorWrite,n.clipIntersection=this.clipIntersection,n.clipShadows=this.clipShadows,n.stencilWriteMask=this.stencilWriteMask,n.stencilFunc=this.stencilFunc,n.stencilRef=this.stencilRef,n.stencilFuncMask=this.stencilFuncMask,n.stencilFail=this.stencilFail,n.stencilZFail=this.stencilZFail,n.stencilZPass=this.stencilZPass,n.stencilWrite=this.stencilWrite,n.polygonOffset=this.polygonOffset,n.polygonOffsetFactor=this.polygonOffsetFactor,n.polygonOffsetUnits=this.polygonOffsetUnits,n.dithering=this.dithering,n.alphaTest=this.alphaTest,n.alphaHash=this.alphaHash,n.alphaToCoverage=this.alphaToCoverage,n.premultipliedAlpha=this.premultipliedAlpha,n.forceSinglePass=this.forceSinglePass,n.allowOverride=this.allowOverride,n.visible=this.visible,n.toneMapped=this.toneMapped,n.name=this.name,this.color&&this.color.isColor&&(n.color=this.color.getHex()),this.roughness!==void 0&&(n.roughness=this.roughness),this.metalness!==void 0&&(n.metalness=this.metalness),this.sheen!==void 0&&(n.sheen=this.sheen),this.sheenColor&&this.sheenColor.isColor&&(n.sheenColor=this.sheenColor.getHex()),this.sheenRoughness!==void 0&&(n.sheenRoughness=this.sheenRoughness),this.emissive&&this.emissive.isColor&&(n.emissive=this.emissive.getHex()),this.emissiveIntensity!==void 0&&(n.emissiveIntensity=this.emissiveIntensity),this.specular&&this.specular.isColor&&(n.specular=this.specular.getHex()),this.specularIntensity!==void 0&&(n.specularIntensity=this.specularIntensity),this.specularColor&&this.specularColor.isColor&&(n.specularColor=this.specularColor.getHex()),this.shininess!==void 0&&(n.shininess=this.shininess),this.clearcoat!==void 0&&(n.clearcoat=this.clearcoat),this.clearcoatRoughness!==void 0&&(n.clearcoatRoughness=this.clearcoatRoughness),this.diffuseRoughness!==void 0&&(n.diffuseRoughness=this.diffuseRoughness),this.diffuseRoughnessMap&&this.diffuseRoughnessMap.isTexture&&(n.diffuseRoughnessMap=this.diffuseRoughnessMap.toJSON(e).uuid),this.clearcoatMap&&this.clearcoatMap.isTexture&&(n.clearcoatMap=this.clearcoatMap.toJSON(e).uuid),this.clearcoatRoughnessMap&&this.clearcoatRoughnessMap.isTexture&&(n.clearcoatRoughnessMap=this.clearcoatRoughnessMap.toJSON(e).uuid),this.clearcoatNormalMap&&this.clearcoatNormalMap.isTexture&&(n.clearcoatNormalMap=this.clearcoatNormalMap.toJSON(e).uuid,n.clearcoatNormalScale=this.clearcoatNormalScale.toArray()),this.sheenColorMap&&this.sheenColorMap.isTexture&&(n.sheenColorMap=this.sheenColorMap.toJSON(e).uuid),this.sheenRoughnessMap&&this.sheenRoughnessMap.isTexture&&(n.sheenRoughnessMap=this.sheenRoughnessMap.toJSON(e).uuid),this.dispersion!==void 0&&(n.dispersion=this.dispersion),this.retroreflectivity!==void 0&&(n.retroreflectivity=this.retroreflectivity),this.iridescence!==void 0&&(n.iridescence=this.iridescence),this.iridescenceIOR!==void 0&&(n.iridescenceIOR=this.iridescenceIOR),this.iridescenceThicknessMinimum!==void 0&&(n.iridescenceThicknessMinimum=this.iridescenceThicknessMinimum),this.iridescenceThicknessMaximum!==void 0&&(n.iridescenceThicknessMaximum=this.iridescenceThicknessMaximum),this.iridescenceMap&&this.iridescenceMap.isTexture&&(n.iridescenceMap=this.iridescenceMap.toJSON(e).uuid),this.iridescenceThicknessMap&&this.iridescenceThicknessMap.isTexture&&(n.iridescenceThicknessMap=this.iridescenceThicknessMap.toJSON(e).uuid),this.anisotropy!==void 0&&(n.anisotropy=this.anisotropy),this.anisotropyRotation!==void 0&&(n.anisotropyRotation=this.anisotropyRotation),this.anisotropyMap&&this.anisotropyMap.isTexture&&(n.anisotropyMap=this.anisotropyMap.toJSON(e).uuid),this.map&&this.map.isTexture&&(n.map=this.map.toJSON(e).uuid),this.matcap&&this.matcap.isTexture&&(n.matcap=this.matcap.toJSON(e).uuid),this.alphaMap&&this.alphaMap.isTexture&&(n.alphaMap=this.alphaMap.toJSON(e).uuid),this.lightMap&&this.lightMap.isTexture&&(n.lightMap=this.lightMap.toJSON(e).uuid,n.lightMapIntensity=this.lightMapIntensity),this.aoMap&&this.aoMap.isTexture&&(n.aoMap=this.aoMap.toJSON(e).uuid,n.aoMapIntensity=this.aoMapIntensity),this.bumpMap&&this.bumpMap.isTexture&&(n.bumpMap=this.bumpMap.toJSON(e).uuid,n.bumpScale=this.bumpScale),this.normalMap&&this.normalMap.isTexture&&(n.normalMap=this.normalMap.toJSON(e).uuid,n.normalMapType=this.normalMapType,n.normalScale=this.normalScale.toArray()),this.displacementMap&&this.displacementMap.isTexture&&(n.displacementMap=this.displacementMap.toJSON(e).uuid,n.displacementScale=this.displacementScale,n.displacementBias=this.displacementBias),this.roughnessMap&&this.roughnessMap.isTexture&&(n.roughnessMap=this.roughnessMap.toJSON(e).uuid),this.metalnessMap&&this.metalnessMap.isTexture&&(n.metalnessMap=this.metalnessMap.toJSON(e).uuid),this.emissiveMap&&this.emissiveMap.isTexture&&(n.emissiveMap=this.emissiveMap.toJSON(e).uuid),this.specularMap&&this.specularMap.isTexture&&(n.specularMap=this.specularMap.toJSON(e).uuid),this.specularIntensityMap&&this.specularIntensityMap.isTexture&&(n.specularIntensityMap=this.specularIntensityMap.toJSON(e).uuid),this.specularColorMap&&this.specularColorMap.isTexture&&(n.specularColorMap=this.specularColorMap.toJSON(e).uuid),this.envMap&&this.envMap.isTexture&&(n.envMap=this.envMap.toJSON(e).uuid,this.combine!==void 0&&(n.combine=this.combine)),this.envMapRotation!==void 0&&(n.envMapRotation=this.envMapRotation.toArray()),this.envMapIntensity!==void 0&&(n.envMapIntensity=this.envMapIntensity),this.reflectivity!==void 0&&(n.reflectivity=this.reflectivity),this.refractionRatio!==void 0&&(n.refractionRatio=this.refractionRatio),this.gradientMap&&this.gradientMap.isTexture&&(n.gradientMap=this.gradientMap.toJSON(e).uuid),this.transmission!==void 0&&(n.transmission=this.transmission),this.transmissionMap&&this.transmissionMap.isTexture&&(n.transmissionMap=this.transmissionMap.toJSON(e).uuid),this.thickness!==void 0&&(n.thickness=this.thickness),this.thicknessMap&&this.thicknessMap.isTexture&&(n.thicknessMap=this.thicknessMap.toJSON(e).uuid),this.attenuationDistance!==void 0&&(n.attenuationDistance=this.attenuationDistance),this.attenuationColor!==void 0&&(n.attenuationColor=this.attenuationColor.getHex()),this.size!==void 0&&(n.size=this.size),this.sizeAttenuation!==void 0&&(n.sizeAttenuation=this.sizeAttenuation),Array.isArray(this.clippingPlanes)&&this.clippingPlanes.length>0&&(n.clippingPlanes=this.clippingPlanes.map(r=>r.toJSON())),this.rotation!==void 0&&(n.rotation=this.rotation),this.depthPacking!==void 0&&(n.depthPacking=this.depthPacking),this.linewidth!==void 0&&(n.linewidth=this.linewidth),this.linecap!==void 0&&(n.linecap=this.linecap),this.linejoin!==void 0&&(n.linejoin=this.linejoin),this.dashSize!==void 0&&(n.dashSize=this.dashSize),this.gapSize!==void 0&&(n.gapSize=this.gapSize),this.scale!==void 0&&(n.scale=this.scale),this.wireframe!==void 0&&(n.wireframe=this.wireframe),this.wireframeLinewidth!==void 0&&(n.wireframeLinewidth=this.wireframeLinewidth),this.wireframeLinecap!==void 0&&(n.wireframeLinecap=this.wireframeLinecap),this.wireframeLinejoin!==void 0&&(n.wireframeLinejoin=this.wireframeLinejoin),this.flatShading!==void 0&&(n.flatShading=this.flatShading),this.fog!==void 0&&(n.fog=this.fog),Object.keys(this.userData).length>0&&(n.userData=this.userData);function s(r){const a=[];for(const o in r){const l=r[o];delete l.metadata,a.push(l)}return a}if(t){const r=s(e.textures),a=s(e.images);r.length>0&&(n.textures=r),a.length>0&&(n.images=a)}return n}fromJSON(e,t){if(e.uuid!==void 0&&(this.uuid=e.uuid),e.name!==void 0&&(this.name=e.name),e.color!==void 0&&this.color!==void 0&&this.color.setHex(e.color),e.roughness!==void 0&&(this.roughness=e.roughness),e.metalness!==void 0&&(this.metalness=e.metalness),e.sheen!==void 0&&(this.sheen=e.sheen),e.sheenColor!==void 0&&(this.sheenColor=new Be().setHex(e.sheenColor)),e.sheenRoughness!==void 0&&(this.sheenRoughness=e.sheenRoughness),e.emissive!==void 0&&this.emissive!==void 0&&this.emissive.setHex(e.emissive),e.specular!==void 0&&this.specular!==void 0&&this.specular.setHex(e.specular),e.specularIntensity!==void 0&&(this.specularIntensity=e.specularIntensity),e.specularColor!==void 0&&this.specularColor!==void 0&&this.specularColor.setHex(e.specularColor),e.shininess!==void 0&&(this.shininess=e.shininess),e.clearcoat!==void 0&&(this.clearcoat=e.clearcoat),e.clearcoatRoughness!==void 0&&(this.clearcoatRoughness=e.clearcoatRoughness),e.diffuseRoughness!==void 0&&(this.diffuseRoughness=e.diffuseRoughness),e.dispersion!==void 0&&(this.dispersion=e.dispersion),e.retroreflectivity!==void 0&&(this.retroreflectivity=e.retroreflectivity),e.iridescence!==void 0&&(this.iridescence=e.iridescence),e.iridescenceIOR!==void 0&&(this.iridescenceIOR=e.iridescenceIOR),e.iridescenceThicknessMinimum!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum),e.iridescenceThicknessMaximum!==void 0&&(this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum),e.iridescenceThicknessRange!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessRange[0],this.iridescenceThicknessMaximum=e.iridescenceThicknessRange[1]),e.transmission!==void 0&&(this.transmission=e.transmission),e.thickness!==void 0&&(this.thickness=e.thickness),e.attenuationDistance!==void 0&&(this.attenuationDistance=e.attenuationDistance),e.attenuationColor!==void 0&&this.attenuationColor!==void 0&&this.attenuationColor.setHex(e.attenuationColor),e.anisotropy!==void 0&&(this.anisotropy=e.anisotropy),e.anisotropyRotation!==void 0&&(this.anisotropyRotation=e.anisotropyRotation),e.fog!==void 0&&(this.fog=e.fog),e.flatShading!==void 0&&(this.flatShading=e.flatShading),e.blending!==void 0&&(this.blending=e.blending),e.combine!==void 0&&(this.combine=e.combine),e.side!==void 0&&(this.side=e.side),e.shadowSide!==void 0&&(this.shadowSide=e.shadowSide),e.opacity!==void 0&&(this.opacity=e.opacity),e.transparent!==void 0&&(this.transparent=e.transparent),e.alphaTest!==void 0&&(this.alphaTest=e.alphaTest),e.alphaHash!==void 0&&(this.alphaHash=e.alphaHash),e.depthFunc!==void 0&&(this.depthFunc=e.depthFunc),e.depthTest!==void 0&&(this.depthTest=e.depthTest),e.depthWrite!==void 0&&(this.depthWrite=e.depthWrite),e.colorWrite!==void 0&&(this.colorWrite=e.colorWrite),e.clippingPlanes!==void 0&&(this.clippingPlanes=e.clippingPlanes.map(n=>new Gi().fromJSON(n))),e.clipIntersection!==void 0&&(this.clipIntersection=e.clipIntersection),e.clipShadows!==void 0&&(this.clipShadows=e.clipShadows),e.depthPacking!==void 0&&(this.depthPacking=e.depthPacking),e.blendSrc!==void 0&&(this.blendSrc=e.blendSrc),e.blendDst!==void 0&&(this.blendDst=e.blendDst),e.blendEquation!==void 0&&(this.blendEquation=e.blendEquation),e.blendSrcAlpha!==void 0&&(this.blendSrcAlpha=e.blendSrcAlpha),e.blendDstAlpha!==void 0&&(this.blendDstAlpha=e.blendDstAlpha),e.blendEquationAlpha!==void 0&&(this.blendEquationAlpha=e.blendEquationAlpha),e.blendColor!==void 0&&this.blendColor!==void 0&&this.blendColor.setHex(e.blendColor),e.blendAlpha!==void 0&&(this.blendAlpha=e.blendAlpha),e.stencilWriteMask!==void 0&&(this.stencilWriteMask=e.stencilWriteMask),e.stencilFunc!==void 0&&(this.stencilFunc=e.stencilFunc),e.stencilRef!==void 0&&(this.stencilRef=e.stencilRef),e.stencilFuncMask!==void 0&&(this.stencilFuncMask=e.stencilFuncMask),e.stencilFail!==void 0&&(this.stencilFail=e.stencilFail),e.stencilZFail!==void 0&&(this.stencilZFail=e.stencilZFail),e.stencilZPass!==void 0&&(this.stencilZPass=e.stencilZPass),e.stencilWrite!==void 0&&(this.stencilWrite=e.stencilWrite),e.wireframe!==void 0&&(this.wireframe=e.wireframe),e.wireframeLinewidth!==void 0&&(this.wireframeLinewidth=e.wireframeLinewidth),e.wireframeLinecap!==void 0&&(this.wireframeLinecap=e.wireframeLinecap),e.wireframeLinejoin!==void 0&&(this.wireframeLinejoin=e.wireframeLinejoin),e.rotation!==void 0&&(this.rotation=e.rotation),e.linewidth!==void 0&&(this.linewidth=e.linewidth),e.linecap!==void 0&&(this.linecap=e.linecap),e.linejoin!==void 0&&(this.linejoin=e.linejoin),e.dashSize!==void 0&&(this.dashSize=e.dashSize),e.gapSize!==void 0&&(this.gapSize=e.gapSize),e.scale!==void 0&&(this.scale=e.scale),e.polygonOffset!==void 0&&(this.polygonOffset=e.polygonOffset),e.polygonOffsetFactor!==void 0&&(this.polygonOffsetFactor=e.polygonOffsetFactor),e.polygonOffsetUnits!==void 0&&(this.polygonOffsetUnits=e.polygonOffsetUnits),e.dithering!==void 0&&(this.dithering=e.dithering),e.alphaToCoverage!==void 0&&(this.alphaToCoverage=e.alphaToCoverage),e.premultipliedAlpha!==void 0&&(this.premultipliedAlpha=e.premultipliedAlpha),e.forceSinglePass!==void 0&&(this.forceSinglePass=e.forceSinglePass),e.allowOverride!==void 0&&(this.allowOverride=e.allowOverride),e.visible!==void 0&&(this.visible=e.visible),e.toneMapped!==void 0&&(this.toneMapped=e.toneMapped),e.userData!==void 0&&(this.userData=e.userData),e.vertexColors!==void 0&&(typeof e.vertexColors=="number"?this.vertexColors=e.vertexColors>0:this.vertexColors=e.vertexColors),e.size!==void 0&&(this.size=e.size),e.sizeAttenuation!==void 0&&(this.sizeAttenuation=e.sizeAttenuation),e.map!==void 0&&(this.map=t[e.map]||null),e.matcap!==void 0&&(this.matcap=t[e.matcap]||null),e.alphaMap!==void 0&&(this.alphaMap=t[e.alphaMap]||null),e.bumpMap!==void 0&&(this.bumpMap=t[e.bumpMap]||null),e.bumpScale!==void 0&&(this.bumpScale=e.bumpScale),e.normalMap!==void 0&&(this.normalMap=t[e.normalMap]||null),e.normalMapType!==void 0&&(this.normalMapType=e.normalMapType),e.normalScale!==void 0){let n=e.normalScale;Array.isArray(n)===!1&&(n=[n,n]),this.normalScale=new re().fromArray(n)}return e.displacementMap!==void 0&&(this.displacementMap=t[e.displacementMap]||null),e.displacementScale!==void 0&&(this.displacementScale=e.displacementScale),e.displacementBias!==void 0&&(this.displacementBias=e.displacementBias),e.roughnessMap!==void 0&&(this.roughnessMap=t[e.roughnessMap]||null),e.metalnessMap!==void 0&&(this.metalnessMap=t[e.metalnessMap]||null),e.emissiveMap!==void 0&&(this.emissiveMap=t[e.emissiveMap]||null),e.emissiveIntensity!==void 0&&(this.emissiveIntensity=e.emissiveIntensity),e.specularMap!==void 0&&(this.specularMap=t[e.specularMap]||null),e.specularIntensityMap!==void 0&&(this.specularIntensityMap=t[e.specularIntensityMap]||null),e.specularColorMap!==void 0&&(this.specularColorMap=t[e.specularColorMap]||null),e.envMap!==void 0&&(this.envMap=t[e.envMap]||null),e.envMapRotation!==void 0&&this.envMapRotation.fromArray(e.envMapRotation),e.envMapIntensity!==void 0&&(this.envMapIntensity=e.envMapIntensity),e.reflectivity!==void 0&&(this.reflectivity=e.reflectivity),e.refractionRatio!==void 0&&(this.refractionRatio=e.refractionRatio),e.lightMap!==void 0&&(this.lightMap=t[e.lightMap]||null),e.lightMapIntensity!==void 0&&(this.lightMapIntensity=e.lightMapIntensity),e.aoMap!==void 0&&(this.aoMap=t[e.aoMap]||null),e.aoMapIntensity!==void 0&&(this.aoMapIntensity=e.aoMapIntensity),e.gradientMap!==void 0&&(this.gradientMap=t[e.gradientMap]||null),e.clearcoatMap!==void 0&&(this.clearcoatMap=t[e.clearcoatMap]||null),e.clearcoatRoughnessMap!==void 0&&(this.clearcoatRoughnessMap=t[e.clearcoatRoughnessMap]||null),e.clearcoatNormalMap!==void 0&&(this.clearcoatNormalMap=t[e.clearcoatNormalMap]||null),e.clearcoatNormalScale!==void 0&&(this.clearcoatNormalScale=new re().fromArray(e.clearcoatNormalScale)),e.diffuseRoughnessMap!==void 0&&(this.diffuseRoughnessMap=t[e.diffuseRoughnessMap]||null),e.iridescenceMap!==void 0&&(this.iridescenceMap=t[e.iridescenceMap]||null),e.iridescenceThicknessMap!==void 0&&(this.iridescenceThicknessMap=t[e.iridescenceThicknessMap]||null),e.transmissionMap!==void 0&&(this.transmissionMap=t[e.transmissionMap]||null),e.thicknessMap!==void 0&&(this.thicknessMap=t[e.thicknessMap]||null),e.anisotropyMap!==void 0&&(this.anisotropyMap=t[e.anisotropyMap]||null),e.sheenColorMap!==void 0&&(this.sheenColorMap=t[e.sheenColorMap]||null),e.sheenRoughnessMap!==void 0&&(this.sheenRoughnessMap=t[e.sheenRoughnessMap]||null),this}clone(){return new this.constructor().copy(this)}copy(e){this.name=e.name,this.blending=e.blending,this.side=e.side,this.vertexColors=e.vertexColors,this.opacity=e.opacity,this.transparent=e.transparent,this.blendSrc=e.blendSrc,this.blendDst=e.blendDst,this.blendEquation=e.blendEquation,this.blendSrcAlpha=e.blendSrcAlpha,this.blendDstAlpha=e.blendDstAlpha,this.blendEquationAlpha=e.blendEquationAlpha,this.blendColor.copy(e.blendColor),this.blendAlpha=e.blendAlpha,this.depthFunc=e.depthFunc,this.depthTest=e.depthTest,this.depthWrite=e.depthWrite,this.stencilWriteMask=e.stencilWriteMask,this.stencilFunc=e.stencilFunc,this.stencilRef=e.stencilRef,this.stencilFuncMask=e.stencilFuncMask,this.stencilFail=e.stencilFail,this.stencilZFail=e.stencilZFail,this.stencilZPass=e.stencilZPass,this.stencilWrite=e.stencilWrite;const t=e.clippingPlanes;let n=null;if(t!==null){const s=t.length;n=new Array(s);for(let r=0;r!==s;++r)n[r]=t[r].clone()}return this.clippingPlanes=n,this.clipIntersection=e.clipIntersection,this.clipShadows=e.clipShadows,this.shadowSide=e.shadowSide,this.colorWrite=e.colorWrite,this.precision=e.precision,this.polygonOffset=e.polygonOffset,this.polygonOffsetFactor=e.polygonOffsetFactor,this.polygonOffsetUnits=e.polygonOffsetUnits,this.dithering=e.dithering,this.alphaTest=e.alphaTest,this.alphaHash=e.alphaHash,this.alphaToCoverage=e.alphaToCoverage,this.premultipliedAlpha=e.premultipliedAlpha,this.forceSinglePass=e.forceSinglePass,this.allowOverride=e.allowOverride,this.visible=e.visible,this.toneMapped=e.toneMapped,this.userData=JSON.parse(JSON.stringify(e.userData)),this}dispose(){this.dispatchEvent({type:"dispose"})}set needsUpdate(e){e===!0&&this.version++}}class s0 extends Yn{constructor(e){super(),this.isSpriteMaterial=!0,this.type="SpriteMaterial",this.color=new Be(16777215),this.map=null,this.alphaMap=null,this.rotation=0,this.sizeAttenuation=!0,this.transparent=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.rotation=e.rotation,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}let er;const Jr=new D,tr=new D,nr=new D,ir=new re,Zr=new re,r0=new Ye,bo=new D,Qr=new D,vo=new D,pf=new re,Cc=new re,mf=new re;class Ev extends Ct{constructor(e=new s0){if(super(),this.isSprite=!0,this.type="Sprite",er===void 0){er=new Gt;const t=new Float32Array([-.5,-.5,0,0,0,.5,-.5,0,1,0,.5,.5,0,1,1,-.5,.5,0,0,1]),n=new i0(t,5);er.setIndex([0,1,2,0,2,3]),er.setAttribute("position",new qa(n,3,0,!1)),er.setAttribute("uv",new qa(n,2,3,!1))}this.geometry=er,this.material=e,this.center=new re(.5,.5),this.count=1}intersectsFrustum(e){return e.intersectsSprite(this)}raycast(e,t){e.camera===null&&Ke('Sprite: "Raycaster.camera" needs to be set in order to raycast against sprites.'),tr.setFromMatrixScale(this.matrixWorld),r0.copy(e.camera.matrixWorld),this.modelViewMatrix.multiplyMatrices(e.camera.matrixWorldInverse,this.matrixWorld),nr.setFromMatrixPosition(this.modelViewMatrix),e.camera.isPerspectiveCamera&&this.material.sizeAttenuation===!1&&tr.multiplyScalar(-nr.z);const n=this.material.rotation;let s,r;n!==0&&(r=Math.cos(n),s=Math.sin(n));const a=this.center;_o(bo.set(-.5,-.5,0),nr,a,tr,s,r),_o(Qr.set(.5,-.5,0),nr,a,tr,s,r),_o(vo.set(.5,.5,0),nr,a,tr,s,r),pf.set(0,0),Cc.set(1,0),mf.set(1,1);let o=e.ray.intersectTriangle(bo,Qr,vo,!1,Jr);if(o===null&&(_o(Qr.set(-.5,.5,0),nr,a,tr,s,r),Cc.set(0,1),o=e.ray.intersectTriangle(bo,vo,Qr,!1,Jr),o===null))return;const l=e.ray.origin.distanceTo(Jr);l<e.near||l>e.far||t.push({distance:l,point:Jr.clone(),uv:Wn.getInterpolation(Jr,bo,Qr,vo,pf,Cc,mf,new re),face:null,object:this})}copy(e,t){return super.copy(e,t),e.center!==void 0&&this.center.copy(e.center),this.material=e.material,this}toJSON(e){const t=super.toJSON(e);return t.object.center=this.center.toArray(),t}}function _o(i,e,t,n,s,r){ir.subVectors(i,t).addScalar(.5).multiply(n),s!==void 0?(Zr.x=r*ir.x-s*ir.y,Zr.y=s*ir.x+r*ir.y):Zr.copy(ir),i.copy(e),i.x+=Zr.x,i.y+=Zr.y,i.applyMatrix4(r0)}const Ni=new D,Pc=new D,xo=new D,yo=new D;class Br{constructor(e=new D,t=new D(0,0,-1)){this.origin=e,this.direction=t}set(e,t){return this.origin.copy(e),this.direction.copy(t),this}copy(e){return this.origin.copy(e.origin),this.direction.copy(e.direction),this}at(e,t){return t.copy(this.origin).addScaledVector(this.direction,e)}lookAt(e){return this.direction.copy(e).sub(this.origin).normalize(),this}recast(e){return this.origin.copy(this.at(e,Ni)),this}closestPointToPoint(e,t){t.subVectors(e,this.origin);const n=t.dot(this.direction);return n<0?t.copy(this.origin):t.copy(this.origin).addScaledVector(this.direction,n)}distanceToPoint(e){return Math.sqrt(this.distanceSqToPoint(e))}distanceSqToPoint(e){const t=Ni.subVectors(e,this.origin).dot(this.direction);return t<0?this.origin.distanceToSquared(e):(Ni.copy(this.origin).addScaledVector(this.direction,t),Ni.distanceToSquared(e))}distanceSqToSegment(e,t,n,s){Pc.copy(e).add(t).multiplyScalar(.5),xo.copy(t).sub(e).normalize(),yo.copy(this.origin).sub(Pc);const r=e.distanceTo(t)*.5,a=-this.direction.dot(xo),o=yo.dot(this.direction),l=-yo.dot(xo),c=yo.lengthSq(),h=Math.abs(1-a*a);let u,d,f,m;if(h>0)if(u=a*l-o,d=a*o-l,m=r*h,u>=0)if(d>=-m)if(d<=m){const b=1/h;u*=b,d*=b,f=u*(u+a*d+2*o)+d*(a*u+d+2*l)+c}else d=r,u=Math.max(0,-(a*d+o)),f=-u*u+d*(d+2*l)+c;else d=-r,u=Math.max(0,-(a*d+o)),f=-u*u+d*(d+2*l)+c;else d<=-m?(u=Math.max(0,-(-a*r+o)),d=u>0?-r:Math.min(Math.max(-r,-l),r),f=-u*u+d*(d+2*l)+c):d<=m?(u=0,d=Math.min(Math.max(-r,-l),r),f=d*(d+2*l)+c):(u=Math.max(0,-(a*r+o)),d=u>0?r:Math.min(Math.max(-r,-l),r),f=-u*u+d*(d+2*l)+c);else d=a>0?-r:r,u=Math.max(0,-(a*d+o)),f=-u*u+d*(d+2*l)+c;return n&&n.copy(this.origin).addScaledVector(this.direction,u),s&&s.copy(Pc).addScaledVector(xo,d),f}intersectSphere(e,t){if(e.radius<0)return null;Ni.subVectors(e.center,this.origin);const n=Ni.dot(this.direction),s=Ni.dot(Ni)-n*n,r=e.radius*e.radius;if(s>r)return null;const a=Math.sqrt(r-s),o=n-a,l=n+a;return l<0?null:o<0?this.at(l,t):this.at(o,t)}intersectsSphere(e){return e.radius<0?!1:this.distanceSqToPoint(e.center)<=e.radius*e.radius}distanceToPlane(e){const t=e.normal.dot(this.direction);if(t===0)return e.distanceToPoint(this.origin)===0?0:null;const n=-(this.origin.dot(e.normal)+e.constant)/t;return n>=0?n:null}intersectPlane(e,t){const n=this.distanceToPlane(e);return n===null?null:this.at(n,t)}intersectsPlane(e){const t=e.distanceToPoint(this.origin);return t===0||e.normal.dot(this.direction)*t<0}intersectBox(e,t){let n,s,r,a,o,l;const c=1/this.direction.x,h=1/this.direction.y,u=1/this.direction.z,d=this.origin;return c>=0?(n=(e.min.x-d.x)*c,s=(e.max.x-d.x)*c):(n=(e.max.x-d.x)*c,s=(e.min.x-d.x)*c),h>=0?(r=(e.min.y-d.y)*h,a=(e.max.y-d.y)*h):(r=(e.max.y-d.y)*h,a=(e.min.y-d.y)*h),n>a||r>s||((r>n||isNaN(n))&&(n=r),(a<s||isNaN(s))&&(s=a),u>=0?(o=(e.min.z-d.z)*u,l=(e.max.z-d.z)*u):(o=(e.max.z-d.z)*u,l=(e.min.z-d.z)*u),n>l||o>s)||((o>n||n!==n)&&(n=o),(l<s||s!==s)&&(s=l),s<0)?null:this.at(n>=0?n:s,t)}intersectsBox(e){return this.intersectBox(e,Ni)!==null}intersectTriangle(e,t,n,s,r){const a=this.origin,o=this.direction,l=o.x,c=o.y,h=o.z,u=e.x-a.x,d=e.y-a.y,f=e.z-a.z,m=t.x-a.x,b=t.y-a.y,g=t.z-a.z,p=n.x-a.x,x=n.y-a.y,y=n.z-a.z,v=Math.abs(l),M=Math.abs(c),w=Math.abs(h);let _,S,L,A,R,N,I,C,U,B,H,J;if(v>=M&&v>=w?(L=l,N=u,U=m,J=p,l>=0?(_=c,S=h,A=d,R=f,I=b,C=g,B=x,H=y):(_=h,S=c,A=f,R=d,I=g,C=b,B=y,H=x)):M>=w?(L=c,N=d,U=b,J=x,c>=0?(_=h,S=l,A=f,R=u,I=g,C=m,B=y,H=p):(_=l,S=h,A=u,R=f,I=m,C=g,B=p,H=y)):(L=h,N=f,U=g,J=y,h>=0?(_=l,S=c,A=u,R=d,I=m,C=b,B=p,H=x):(_=c,S=l,A=d,R=u,I=b,C=m,B=x,H=p)),L===0)return null;const G=_/L,j=S/L,Y=1/L,pe=A-G*N,he=R-j*N,V=I-G*U,ce=C-j*U,Me=B-G*J,Re=H-j*J,de=Me*ce-Re*V,me=pe*Re-he*Me,te=V*he-ce*pe;if(s){if(de<0||me<0||te<0)return null}else if((de<0||me<0||te<0)&&(de>0||me>0||te>0))return null;const se=de+me+te;if(se===0)return null;const le=Y*(de*N+me*U+te*J);return(se>0?le<0:le>0)?null:this.at(le/se,r)}applyMatrix4(e){return this.origin.applyMatrix4(e),this.direction.transformDirection(e),this}equals(e){return e.origin.equals(this.origin)&&e.direction.equals(this.direction)}clone(){return new this.constructor().copy(this)}}class $n extends Yn{constructor(e){super(),this.isMeshBasicMaterial=!0,this.type="MeshBasicMaterial",this.color=new Be(16777215),this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.specularMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new ds,this.combine=Dm,this.reflectivity=1,this.refractionRatio=.98,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.specularMap=e.specularMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.combine=e.combine,this.reflectivity=e.reflectivity,this.refractionRatio=e.refractionRatio,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.fog=e.fog,this}}const gf=new Ye,ys=new Br,So=new Ti,bf=new D,Mo=new D,wo=new D,To=new D,Lc=new D,Eo=new D,vf=new D,Ao=new D;class ht extends Ct{constructor(e=new Gt,t=new $n){super(),this.isMesh=!0,this.type="Mesh",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.count=1,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let r=0,a=s.length;r<a;r++){const o=s[r].name||String(r);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=r}}}}getVertexPosition(e,t){const n=this.geometry,s=n.attributes.position,r=n.morphAttributes.position,a=n.morphTargetsRelative;t.fromBufferAttribute(s,e);const o=this.morphTargetInfluences;if(r&&o){Eo.set(0,0,0);for(let l=0,c=r.length;l<c;l++){const h=o[l],u=r[l];h!==0&&(Lc.fromBufferAttribute(u,e),a?Eo.addScaledVector(Lc,h):Eo.addScaledVector(Lc.sub(t),h))}t.add(Eo)}return t}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.material,r=this.matrixWorld;s!==void 0&&(n.boundingSphere===null&&n.computeBoundingSphere(),So.copy(n.boundingSphere),So.applyMatrix4(r),ys.copy(e.ray).recast(e.near),!(So.containsPoint(ys.origin)===!1&&(ys.intersectSphere(So,bf)===null||ys.origin.distanceToSquared(bf)>(e.far-e.near)**2))&&(gf.copy(r).invert(),ys.copy(e.ray).applyMatrix4(gf),!(n.boundingBox!==null&&ys.intersectsBox(n.boundingBox)===!1)&&this._computeIntersections(e,t,ys)))}_computeIntersections(e,t,n){let s;const r=this.geometry,a=this.material,o=r.index,l=r.attributes.position,c=r.attributes.uv,h=r.attributes.uv1,u=r.attributes.normal,d=r.groups,f=r.drawRange;if(o!==null)if(Array.isArray(a))for(let m=0,b=d.length;m<b;m++){const g=d[m],p=a[g.materialIndex],x=Math.max(g.start,f.start),y=Math.min(o.count,Math.min(g.start+g.count,f.start+f.count));for(let v=x,M=y;v<M;v+=3){const w=o.getX(v),_=o.getX(v+1),S=o.getX(v+2);s=Ro(this,p,e,n,c,h,u,w,_,S),s&&(s.faceIndex=Math.floor(v/3),s.face.materialIndex=g.materialIndex,t.push(s))}}else{const m=Math.max(0,f.start),b=Math.min(o.count,f.start+f.count);for(let g=m,p=b;g<p;g+=3){const x=o.getX(g),y=o.getX(g+1),v=o.getX(g+2);s=Ro(this,a,e,n,c,h,u,x,y,v),s&&(s.faceIndex=Math.floor(g/3),t.push(s))}}else if(l!==void 0)if(Array.isArray(a))for(let m=0,b=d.length;m<b;m++){const g=d[m],p=a[g.materialIndex],x=Math.max(g.start,f.start),y=Math.min(l.count,Math.min(g.start+g.count,f.start+f.count));for(let v=x,M=y;v<M;v+=3){const w=v,_=v+1,S=v+2;s=Ro(this,p,e,n,c,h,u,w,_,S),s&&(s.faceIndex=Math.floor(v/3),s.face.materialIndex=g.materialIndex,t.push(s))}}else{const m=Math.max(0,f.start),b=Math.min(l.count,f.start+f.count);for(let g=m,p=b;g<p;g+=3){const x=g,y=g+1,v=g+2;s=Ro(this,a,e,n,c,h,u,x,y,v),s&&(s.faceIndex=Math.floor(g/3),t.push(s))}}}}function Av(i,e,t,n,s,r,a,o){let l;if(e.side===mn?l=n.intersectTriangle(a,r,s,!0,o):l=n.intersectTriangle(s,r,a,e.side===hs,o),l===null)return null;Ao.copy(o),Ao.applyMatrix4(i.matrixWorld);const c=t.ray.origin.distanceTo(Ao);return c<t.near||c>t.far?null:{distance:c,point:Ao.clone(),object:i}}function Ro(i,e,t,n,s,r,a,o,l,c){i.getVertexPosition(o,Mo),i.getVertexPosition(l,wo),i.getVertexPosition(c,To);const h=Av(i,e,t,n,Mo,wo,To,vf);if(h){const u=new D;Wn.getBarycoord(vf,Mo,wo,To,u),s&&(h.uv=Wn.getInterpolatedAttribute(s,o,l,c,u,new re)),r&&(h.uv1=Wn.getInterpolatedAttribute(r,o,l,c,u,new re)),a&&(h.normal=Wn.getInterpolatedAttribute(a,o,l,c,u,new D),h.normal.dot(n.direction)>0&&h.normal.multiplyScalar(-1));const d={a:o,b:l,c,normal:new D,materialIndex:0};Wn.getNormal(Mo,wo,To,d.normal),h.face=d,h.barycoord=u}return h}const ea=new Lt,_f=new Lt,xf=new Lt,Rv=new Lt,yf=new Ye,Co=new D,Dc=new Ti,Sf=new Ye,Nc=new Br;class Rs extends ht{constructor(e,t){super(e,t),this.isSkinnedMesh=!0,this.type="SkinnedMesh",this.bindMode=jd,this.bindMatrix=new Ye,this.bindMatrixInverse=new Ye,this.boundingBox=null,this.boundingSphere=null}computeBoundingBox(){const e=this.geometry;this.boundingBox===null&&(this.boundingBox=new Bn),this.boundingBox.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,Co),this.boundingBox.expandByPoint(Co)}computeBoundingSphere(){const e=this.geometry;this.boundingSphere===null&&(this.boundingSphere=new Ti),this.boundingSphere.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,Co),this.boundingSphere.expandByPoint(Co)}copy(e,t){return super.copy(e,t),this.bindMode=e.bindMode,this.bindMatrix.copy(e.bindMatrix),this.bindMatrixInverse.copy(e.bindMatrixInverse),this.skeleton=e.skeleton,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}raycast(e,t){const n=this.material,s=this.matrixWorld;n!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),Dc.copy(this.boundingSphere),Dc.applyMatrix4(s),e.ray.intersectsSphere(Dc)!==!1&&(Sf.copy(s).invert(),Nc.copy(e.ray).applyMatrix4(Sf),!(this.boundingBox!==null&&Nc.intersectsBox(this.boundingBox)===!1)&&this._computeIntersections(e,t,Nc)))}getVertexPosition(e,t){return super.getVertexPosition(e,t),this.applyBoneTransform(e,t),t}bind(e,t){this.skeleton=e,t===void 0&&(this.updateMatrixWorld(!0),this.skeleton.calculateInverses(),t=this.matrixWorld),this.bindMatrix.copy(t),this.bindMatrixInverse.copy(t).invert()}pose(){this.skeleton.pose()}normalizeSkinWeights(){const e=new Lt,t=this.geometry.attributes.skinWeight;for(let n=0,s=t.count;n<s;n++){e.fromBufferAttribute(t,n);const r=1/e.manhattanLength();r!==1/0?e.multiplyScalar(r):e.set(1,0,0,0),t.setXYZW(n,e.x,e.y,e.z,e.w)}}updateMatrixWorld(e){super.updateMatrixWorld(e),this.bindMode===jd?this.bindMatrixInverse.copy(this.matrixWorld).invert():this.bindMode===Eb?this.bindMatrixInverse.copy(this.bindMatrix).invert():Ge("SkinnedMesh: Unrecognized bindMode: "+this.bindMode)}applyBoneTransform(e,t){const n=this.skeleton,s=this.geometry;_f.fromBufferAttribute(s.attributes.skinIndex,e),xf.fromBufferAttribute(s.attributes.skinWeight,e),t.isVector4?(ea.copy(t),t.set(0,0,0,0)):(ea.set(t.x,t.y,t.z,1),t.set(0,0,0)),ea.applyMatrix4(this.bindMatrix);for(let r=0;r<4;r++){const a=xf.getComponent(r);if(a!==0){const o=_f.getComponent(r);yf.multiplyMatrices(n.bones[o].matrixWorld,n.boneInverses[o]),t.addScaledVector(Rv.copy(ea).applyMatrix4(yf),a)}}return t.isVector4&&(t.w=ea.w),t.applyMatrix4(this.bindMatrixInverse)}}class a0 extends Ct{constructor(){super(),this.isBone=!0,this.type="Bone"}}class Bs extends Wt{constructor(e=null,t=1,n=1,s,r,a,o,l,c=zt,h=zt,u,d){super(null,a,o,l,c,h,s,r,u,d),this.isDataTexture=!0,this.image={data:e,width:t,height:n},this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}}const Mf=new Ye,Cv=new Ye;class Ku{constructor(e=[],t=[]){this.uuid=ci(),this.bones=e.slice(0),this.boneInverses=t,this.boneMatrices=null,this.previousBoneMatrices=null,this.boneTexture=null,this.previousBoneTexture=null,this.init()}init(){const e=this.bones,t=this.boneInverses;if(this.boneMatrices=new Float32Array(e.length*16),t.length===0)this.calculateInverses();else if(e.length!==t.length){Ge("Skeleton: Number of inverse bone matrices does not match amount of bones."),this.boneInverses=[];for(let n=0,s=this.bones.length;n<s;n++)this.boneInverses.push(new Ye)}}calculateInverses(){this.boneInverses.length=0;for(let e=0,t=this.bones.length;e<t;e++){const n=new Ye;this.bones[e]&&n.copy(this.bones[e].matrixWorld).invert(),this.boneInverses.push(n)}}pose(){for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&n.matrixWorld.copy(this.boneInverses[e]).invert()}for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&(n.parent&&n.parent.isBone?(n.matrix.copy(n.parent.matrixWorld).invert(),n.matrix.multiply(n.matrixWorld)):n.matrix.copy(n.matrixWorld),n.matrix.decompose(n.position,n.quaternion,n.scale))}}update(){const e=this.bones,t=this.boneInverses,n=this.boneMatrices,s=this.boneTexture;for(let r=0,a=e.length;r<a;r++){const o=e[r]?e[r].matrixWorld:Cv;Mf.multiplyMatrices(o,t[r]),Mf.toArray(n,r*16)}s!==null&&(s.needsUpdate=!0)}clone(){return new Ku(this.bones,this.boneInverses)}computeBoneTexture(){let e=Math.sqrt(this.bones.length*4);e=Math.ceil(e/4)*4,e=Math.max(e,4);const t=new Float32Array(e*e*4);t.set(this.boneMatrices);const n=new Bs(t,e,e,jn,An);return n.needsUpdate=!0,this.boneMatrices=t,this.boneTexture=n,this}getBoneByName(e){for(let t=0,n=this.bones.length;t<n;t++){const s=this.bones[t];if(s.name===e)return s}}dispose(){this.boneTexture!==null&&(this.boneTexture.dispose(),this.boneTexture=null),this.previousBoneTexture!==null&&(this.previousBoneTexture.dispose(),this.previousBoneTexture=null)}fromJSON(e,t){this.uuid=e.uuid;for(let n=0,s=e.bones.length;n<s;n++){const r=e.bones[n];let a=t[r];a===void 0&&(Ge("Skeleton: No bone found with UUID:",r),a=new a0),this.bones.push(a),this.boneInverses.push(new Ye().fromArray(e.boneInverses[n]))}return this.init(),this}toJSON(){const e={metadata:{version:4.7,type:"Skeleton",generator:"Skeleton.toJSON"},bones:[],boneInverses:[]};e.uuid=this.uuid;const t=this.bones,n=this.boneInverses;for(let s=0,r=t.length;s<r;s++){const a=t[s];e.bones.push(a.uuid);const o=n[s];e.boneInverses.push(o.toArray())}return e}}class Tl extends Rn{constructor(e,t,n,s=1){super(e,t,n),this.isInstancedBufferAttribute=!0,this.meshPerAttribute=s}copy(e){return super.copy(e),this.meshPerAttribute=e.meshPerAttribute,this}toJSON(){const e=super.toJSON();return e.meshPerAttribute=this.meshPerAttribute,e.isInstancedBufferAttribute=!0,e}}const sr=new Ye,wf=new Ye,Po=[],Tf=new Bn,Pv=new Ye,ta=new ht,na=new Ti;class Lv extends ht{constructor(e,t,n){super(e,t),this.isInstancedMesh=!0,this.instanceMatrix=new Tl(new Float32Array(n*16),16),this.instanceColor=null,this.morphTexture=null,this.count=n,this.boundingBox=null,this.boundingSphere=null;for(let s=0;s<n;s++)this.setMatrixAt(s,Pv)}computeBoundingBox(){const e=this.geometry,t=this.count;this.boundingBox===null&&(this.boundingBox=new Bn),e.boundingBox===null&&e.computeBoundingBox(),this.boundingBox.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,sr),Tf.copy(e.boundingBox).applyMatrix4(sr),this.boundingBox.union(Tf)}computeBoundingSphere(){const e=this.geometry,t=this.count;this.boundingSphere===null&&(this.boundingSphere=new Ti),e.boundingSphere===null&&e.computeBoundingSphere(),this.boundingSphere.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,sr),na.copy(e.boundingSphere).applyMatrix4(sr),this.boundingSphere.union(na)}copy(e,t){return super.copy(e,t),this.instanceMatrix.copy(e.instanceMatrix),this.morphTexture=e.morphTexture!==null?e.morphTexture.clone():null,this.instanceColor=e.instanceColor!==null?e.instanceColor.clone():null,this.count=e.count,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}getColorAt(e,t){return this.instanceColor===null?t.setRGB(1,1,1):t.fromArray(this.instanceColor.array,e*3)}getMatrixAt(e,t){return t.fromArray(this.instanceMatrix.array,e*16)}getMorphAt(e,t){const n=t.morphTargetInfluences,s=this.morphTexture.source.data.data,r=n.length+1,a=e*r+1;for(let o=0;o<n.length;o++)n[o]=s[a+o]}raycast(e,t){const n=this.matrixWorld,s=this.count;if(ta.geometry=this.geometry,ta.material=this.material,ta.material!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),na.copy(this.boundingSphere),na.applyMatrix4(n),e.ray.intersectsSphere(na)!==!1))for(let r=0;r<s;r++){this.getMatrixAt(r,sr),wf.multiplyMatrices(n,sr),ta.matrixWorld=wf,ta.raycast(e,Po);for(let a=0,o=Po.length;a<o;a++){const l=Po[a];l.instanceId=r,l.object=this,t.push(l)}Po.length=0}}setColorAt(e,t){return this.instanceColor===null&&(this.instanceColor=new Tl(new Float32Array(this.instanceMatrix.count*3).fill(1),3)),t.toArray(this.instanceColor.array,e*3),this}setMatrixAt(e,t){return t.toArray(this.instanceMatrix.array,e*16),this}setMorphAt(e,t){const n=t.morphTargetInfluences,s=n.length+1;this.morphTexture===null&&(this.morphTexture=new Bs(new Float32Array(s*this.count),s,this.count,Ou,An));const r=this.morphTexture.source.data.data;let a=0;for(let c=0;c<n.length;c++)a+=n[c];const o=this.geometry.morphTargetsRelative?1:1-a,l=s*e;return r[l]=o,r.set(n,l+1),this}updateMorphTargets(){}dispose(){super.dispose(),this.instanceMatrix.dispose(),this.instanceColor!==null&&this.instanceColor.dispose(),this.morphTexture!==null&&(this.morphTexture.dispose(),this.morphTexture=null)}}const Ss=new Ti,Dv=new re(.5,.5),Lo=new D;class Xa{constructor(e=new Gi,t=new Gi,n=new Gi,s=new Gi,r=new Gi,a=new Gi){this.planes=[e,t,n,s,r,a]}set(e,t,n,s,r,a){const o=this.planes;return o[0].copy(e),o[1].copy(t),o[2].copy(n),o[3].copy(s),o[4].copy(r),o[5].copy(a),this}copy(e){const t=this.planes;for(let n=0;n<6;n++)t[n].copy(e.planes[n]);return this}setFromProjectionMatrix(e,t=ai,n=!1){const s=this.planes,r=e.elements,a=r[0],o=r[1],l=r[2],c=r[3],h=r[4],u=r[5],d=r[6],f=r[7],m=r[8],b=r[9],g=r[10],p=r[11],x=r[12],y=r[13],v=r[14],M=r[15];if(s[0].setComponents(c-a,f-h,p-m,M-x).normalize(),s[1].setComponents(c+a,f+h,p+m,M+x).normalize(),s[2].setComponents(c+o,f+u,p+b,M+y).normalize(),s[3].setComponents(c-o,f-u,p-b,M-y).normalize(),n)s[4].setComponents(l,d,g,v).normalize(),s[5].setComponents(c-l,f-d,p-g,M-v).normalize();else if(s[4].setComponents(c-l,f-d,p-g,M-v).normalize(),t===ai)s[5].setComponents(c+l,f+d,p+g,M+v).normalize();else if(t===Ha)s[5].setComponents(l,d,g,v).normalize();else throw new Error("THREE.Frustum.setFromProjectionMatrix(): Invalid coordinate system: "+t);return this}intersectsObject(e){if(e.boundingSphere!==void 0)e.boundingSphere===null&&e.computeBoundingSphere(),Ss.copy(e.boundingSphere).applyMatrix4(e.matrixWorld);else{const t=e.geometry;t.boundingSphere===null&&t.computeBoundingSphere(),Ss.copy(t.boundingSphere).applyMatrix4(e.matrixWorld)}return this.intersectsSphere(Ss)}intersectsSprite(e){Ss.center.set(0,0,0);const t=Dv.distanceTo(e.center);return Ss.radius=.7071067811865476+t,Ss.applyMatrix4(e.matrixWorld),this.intersectsSphere(Ss)}intersectsSphere(e){const t=this.planes,n=e.center,s=-e.radius;for(let r=0;r<6;r++)if(t[r].distanceToPoint(n)<s)return!1;return!0}intersectsBox(e){const t=this.planes;for(let n=0;n<6;n++){const s=t[n];if(Lo.x=s.normal.x>0?e.max.x:e.min.x,Lo.y=s.normal.y>0?e.max.y:e.min.y,Lo.z=s.normal.z>0?e.max.z:e.min.z,s.distanceToPoint(Lo)<0)return!1}return!0}containsPoint(e){const t=this.planes;for(let n=0;n<6;n++)if(t[n].distanceToPoint(e)<0)return!1;return!0}clone(){return new this.constructor().copy(this)}}const Ef=new Ye;class $u{constructor(){this.coordinateSystem=ai,this._frustums=[],this._count=0}setFromArrayCamera(e){const t=e.cameras,n=this._frustums;for(let s=0;s<t.length;s++){const r=t[s];Ef.multiplyMatrices(r.projectionMatrix,r.matrixWorldInverse),n[s]===void 0&&(n[s]=new Xa),n[s].setFromProjectionMatrix(Ef,r.coordinateSystem,r.reversedDepth)}return this._count=t.length,this}getFrustum(e){return this._frustums[e]}intersectsObject(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsObject(e))return!0;return!1}intersectsSprite(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSprite(e))return!0;return!1}intersectsSphere(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSphere(e))return!0;return!1}intersectsBox(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsBox(e))return!0;return!1}containsPoint(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].containsPoint(e))return!0;return!1}copy(e){this.coordinateSystem=e.coordinateSystem;const t=this._frustums,n=e._frustums;for(let s=0;s<e._count;s++)t[s]===void 0&&(t[s]=new Xa),t[s].copy(n[s]);return this._count=e._count,this}clone(){return new $u().copy(this)}}class o0 extends Yn{constructor(e){super(),this.isLineBasicMaterial=!0,this.type="LineBasicMaterial",this.color=new Be(16777215),this.map=null,this.linewidth=1,this.linecap="round",this.linejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.linewidth=e.linewidth,this.linecap=e.linecap,this.linejoin=e.linejoin,this.fog=e.fog,this}}const El=new D,Al=new D,Af=new Ye,ia=new Br,Do=new Ti,Ic=new D,Rf=new D;class Yu extends Ct{constructor(e=new Gt,t=new o0){super(),this.isLine=!0,this.type="Line",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[0];for(let s=1,r=t.count;s<r;s++)El.fromBufferAttribute(t,s-1),Al.fromBufferAttribute(t,s),n[s]=n[s-1],n[s]+=El.distanceTo(Al);e.setAttribute("lineDistance",new xt(n,1))}else Ge("Line.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,r=e.params.Line.threshold,a=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),Do.copy(n.boundingSphere),Do.applyMatrix4(s),Do.radius+=r,e.ray.intersectsSphere(Do)===!1)return;Af.copy(s).invert(),ia.copy(e.ray).applyMatrix4(Af);const o=r/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=this.isLineSegments?2:1,h=n.index,d=n.attributes.position;if(h!==null){const f=Math.max(0,a.start),m=Math.min(h.count,a.start+a.count);for(let b=f,g=m-1;b<g;b+=c){const p=h.getX(b),x=h.getX(b+1),y=No(this,e,ia,l,p,x,b);y&&t.push(y)}if(this.isLineLoop){const b=h.getX(m-1),g=h.getX(f),p=No(this,e,ia,l,b,g,m-1);p&&t.push(p)}}else{const f=Math.max(0,a.start),m=Math.min(d.count,a.start+a.count);for(let b=f,g=m-1;b<g;b+=c){const p=No(this,e,ia,l,b,b+1,b);p&&t.push(p)}if(this.isLineLoop){const b=No(this,e,ia,l,m-1,f,m-1);b&&t.push(b)}}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let r=0,a=s.length;r<a;r++){const o=s[r].name||String(r);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=r}}}}}function No(i,e,t,n,s,r,a){const o=i.geometry.attributes.position;if(El.fromBufferAttribute(o,s),Al.fromBufferAttribute(o,r),t.distanceSqToSegment(El,Al,Ic,Rf)>n)return;Ic.applyMatrix4(i.matrixWorld);const c=e.ray.origin.distanceTo(Ic);if(!(c<e.near||c>e.far))return{distance:c,point:Rf.clone().applyMatrix4(i.matrixWorld),index:a,face:null,faceIndex:null,barycoord:null,object:i}}const Cf=new D,Pf=new D;class Nv extends Yu{constructor(e,t){super(e,t),this.isLineSegments=!0,this.type="LineSegments"}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[];for(let s=0,r=t.count;s<r;s+=2)Cf.fromBufferAttribute(t,s),Pf.fromBufferAttribute(t,s+1),n[s]=s===0?0:n[s-1],n[s+1]=n[s]+Cf.distanceTo(Pf);e.setAttribute("lineDistance",new xt(n,1))}else Ge("LineSegments.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}}class Iv extends Yu{constructor(e,t){super(e,t),this.isLineLoop=!0,this.type="LineLoop"}}class l0 extends Yn{constructor(e){super(),this.isPointsMaterial=!0,this.type="PointsMaterial",this.color=new Be(16777215),this.map=null,this.alphaMap=null,this.size=1,this.sizeAttenuation=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.size=e.size,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}const Lf=new Ye,nu=new Br,Io=new Ti,Fo=new D;class c0 extends Ct{constructor(e=new Gt,t=new l0){super(),this.isPoints=!0,this.type="Points",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,r=e.params.Points.threshold,a=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),Io.copy(n.boundingSphere),Io.applyMatrix4(s),Io.radius+=r,e.ray.intersectsSphere(Io)===!1)return;Lf.copy(s).invert(),nu.copy(e.ray).applyMatrix4(Lf);const o=r/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=n.index,u=n.attributes.position;if(c!==null){const d=Math.max(0,a.start),f=Math.min(c.count,a.start+a.count);for(let m=d,b=f;m<b;m++){const g=c.getX(m);Fo.fromBufferAttribute(u,g),Df(Fo,g,l,s,e,t,this)}}else{const d=Math.max(0,a.start),f=Math.min(u.count,a.start+a.count);for(let m=d,b=f;m<b;m++)Fo.fromBufferAttribute(u,m),Df(Fo,m,l,s,e,t,this)}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let r=0,a=s.length;r<a;r++){const o=s[r].name||String(r);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=r}}}}}function Df(i,e,t,n,s,r,a){const o=nu.distanceSqToPoint(i);if(o<t){const l=new D;nu.closestPointToPoint(i,l),l.applyMatrix4(n);const c=s.ray.origin.distanceTo(l);if(c<s.near||c>s.far)return;r.push({distance:c,distanceToRay:Math.sqrt(o),point:l,index:e,face:null,faceIndex:null,barycoord:null,object:a})}}class h0 extends Wt{constructor(e=[],t,n,s,r,a,o,l,c,h,u,d){super(null,a,o,l,c,h,s,r,u,d),this.isCompressedTexture=!0,this.image={width:t,height:n},this.mipmaps=e,this.flipY=!1,this.generateMipmaps=!1}}class mR extends h0{constructor(e,t,n,s,r,a){super(e,t,n,r,a),this.isCompressedArrayTexture=!0,this.image.depth=s,this.wrapR=On,this.layerUpdates=new Set}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}addLayerUpdate(e){this.layerUpdates.add(e)}clearLayerUpdates(){this.layerUpdates.clear()}}class gR extends h0{constructor(e,t,n){super(void 0,e[0].width,e[0].height,t,n,Us),this.isCompressedCubeTexture=!0,this.isCubeTexture=!0,this.image=e}}class u0 extends Wt{constructor(e=[],t=Us,n,s,r,a,o,l,c,h){super(e,t,n,s,r,a,o,l,c,h),this.isCubeTexture=!0,this.flipY=!1}get images(){return this.image}set images(e){this.image=e}}class fs extends Wt{constructor(e,t,n,s,r,a,o,l,c){super(e,t,n,s,r,a,o,l,c),this.isCanvasTexture=!0,this.needsUpdate=!0}}class zs extends Wt{constructor(e,t,n=wi,s,r,a,o=zt,l=zt,c,h=us,u=1){if(h!==us&&h!==Wi)throw new Error("THREE.DepthTexture: format must be either THREE.DepthFormat or THREE.DepthStencilFormat");const d={width:e,height:t,depth:u};super(d,s,r,a,o,l,h,n,c),this.isDepthTexture=!0,this.flipY=!1,this.generateMipmaps=!1,this.compareFunction=null}copy(e){return super.copy(e),this.source=new Wu(Object.assign({},e.image)),this.compareFunction=e.compareFunction,this}toJSON(e){const t=super.toJSON(e);return t.compareFunction=this.compareFunction,t}}class d0 extends zs{constructor(e,t=wi,n=Us,s,r,a=zt,o=zt,l,c=us){const h={width:e,height:e,depth:1},u=[h,h,h,h,h,h];super(e,e,t,n,s,r,a,o,l,c),this.image=u,this.isCubeDepthTexture=!0,this.isCubeTexture=!0}get images(){return this.image}set images(e){this.image=e}}class f0 extends Wt{constructor(e=null){super(),this.sourceTexture=e,this.isExternalTexture=!0}copy(e){return super.copy(e),this.sourceTexture=e.sourceTexture,this}}class oi extends Gt{constructor(e=1,t=1,n=1,s=1,r=1,a=1){super(),this.type="BoxGeometry",this.parameters={width:e,height:t,depth:n,widthSegments:s,heightSegments:r,depthSegments:a};const o=this;s=Math.floor(s),r=Math.floor(r),a=Math.floor(a);const l=[],c=[],h=[],u=[];let d=0,f=0;m("z","y","x",-1,-1,n,t,e,a,r,0),m("z","y","x",1,-1,n,t,-e,a,r,1),m("x","z","y",1,1,e,n,t,s,a,2),m("x","z","y",1,-1,e,n,-t,s,a,3),m("x","y","z",1,-1,e,t,n,s,r,4),m("x","y","z",-1,-1,e,t,-n,s,r,5),this.setIndex(l),this.setAttribute("position",new xt(c,3)),this.setAttribute("normal",new xt(h,3)),this.setAttribute("uv",new xt(u,2));function m(b,g,p,x,y,v,M,w,_,S,L){const A=v/_,R=M/S,N=v/2,I=M/2,C=w/2,U=_+1,B=S+1;let H=0,J=0;const G=new D;for(let j=0;j<B;j++){const Y=j*R-I;for(let pe=0;pe<U;pe++){const he=pe*A-N;G[b]=he*x,G[g]=Y*y,G[p]=C,c.push(G.x,G.y,G.z),G[b]=0,G[g]=0,G[p]=w>0?1:-1,h.push(G.x,G.y,G.z),u.push(pe/_),u.push(1-j/S),H+=1}}for(let j=0;j<S;j++)for(let Y=0;Y<_;Y++){const pe=d+Y+U*j,he=d+Y+U*(j+1),V=d+(Y+1)+U*(j+1),ce=d+(Y+1)+U*j;l.push(pe,he,ce),l.push(he,V,ce),J+=6}o.addGroup(f,J,L),f+=J,d+=H}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new oi(e.width,e.height,e.depth,e.widthSegments,e.heightSegments,e.depthSegments)}}class ja extends Gt{constructor(e=1,t=32,n=0,s=Math.PI*2){super(),this.type="CircleGeometry",this.parameters={radius:e,segments:t,thetaStart:n,thetaLength:s},t=Math.max(3,t);const r=[],a=[],o=[],l=[],c=new D,h=new re;a.push(0,0,0),o.push(0,0,1),l.push(.5,.5);for(let u=0,d=3;u<=t;u++,d+=3){const f=n+u/t*s;c.x=e*Math.cos(f),c.y=e*Math.sin(f),a.push(c.x,c.y,c.z),o.push(0,0,1),h.x=(a[d]/e+1)/2,h.y=(a[d+1]/e+1)/2,l.push(h.x,h.y)}for(let u=1;u<=t;u++)r.push(u,u+1,0);this.setIndex(r),this.setAttribute("position",new xt(a,3)),this.setAttribute("normal",new xt(o,3)),this.setAttribute("uv",new xt(l,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ja(e.radius,e.segments,e.thetaStart,e.thetaLength)}}class Vl extends Gt{constructor(e=1,t=1,n=1,s=32,r=1,a=!1,o=0,l=Math.PI*2){super(),this.type="CylinderGeometry",this.parameters={radiusTop:e,radiusBottom:t,height:n,radialSegments:s,heightSegments:r,openEnded:a,thetaStart:o,thetaLength:l};const c=this;s=Math.floor(s),r=Math.floor(r);const h=[],u=[],d=[],f=[];let m=0;const b=[],g=n/2;let p=0;x(),a===!1&&(e>0&&y(!0),t>0&&y(!1)),this.setIndex(h),this.setAttribute("position",new xt(u,3)),this.setAttribute("normal",new xt(d,3)),this.setAttribute("uv",new xt(f,2));function x(){const v=new D,M=new D;let w=0;const _=(t-e)/n;for(let S=0;S<=r;S++){const L=[],A=S/r,R=A*(t-e)+e;for(let N=0;N<=s;N++){const I=N/s,C=I*l+o,U=Math.sin(C),B=Math.cos(C);M.x=R*U,M.y=-A*n+g,M.z=R*B,u.push(M.x,M.y,M.z),v.set(U,_,B).normalize(),d.push(v.x,v.y,v.z),f.push(I,1-A),L.push(m++)}b.push(L)}for(let S=0;S<s;S++)for(let L=0;L<r;L++){const A=b[L][S],R=b[L+1][S],N=b[L+1][S+1],I=b[L][S+1];(e>0||L!==0)&&(h.push(A,R,I),w+=3),(t>0||L!==r-1)&&(h.push(R,N,I),w+=3)}c.addGroup(p,w,0),p+=w}function y(v){const M=m,w=new re,_=new D;let S=0;const L=v===!0?e:t,A=v===!0?1:-1;for(let N=1;N<=s;N++)u.push(0,g*A,0),d.push(0,A,0),f.push(.5,.5),m++;const R=m;for(let N=0;N<=s;N++){const C=N/s*l+o,U=Math.cos(C),B=Math.sin(C);_.x=L*B,_.y=g*A,_.z=L*U,u.push(_.x,_.y,_.z),d.push(0,A,0),w.x=U*.5+.5,w.y=B*.5*A+.5,f.push(w.x,w.y),m++}for(let N=0;N<s;N++){const I=M+N,C=R+N;v===!0?h.push(C,C+1,I):h.push(C+1,C,I),S+=3}c.addGroup(p,S,v===!0?1:2),p+=S}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Vl(e.radiusTop,e.radiusBottom,e.height,e.radialSegments,e.heightSegments,e.openEnded,e.thetaStart,e.thetaLength)}}class Ei{constructor(){this.type="Curve",this.arcLengthDivisions=200,this.needsUpdate=!1,this.cacheArcLengths=null}getPoint(){Ge("Curve: .getPoint() not implemented.")}getPointAt(e,t){const n=this.getUtoTmapping(e);return this.getPoint(n,t)}getPoints(e=5){const t=[];for(let n=0;n<=e;n++)t.push(this.getPoint(n/e));return t}getSpacedPoints(e=5){const t=[];for(let n=0;n<=e;n++)t.push(this.getPointAt(n/e));return t}getLength(){const e=this.getLengths();return e[e.length-1]}getLengths(e=this.arcLengthDivisions){if(this.cacheArcLengths&&this.cacheArcLengths.length===e+1&&!this.needsUpdate)return this.cacheArcLengths;this.needsUpdate=!1;const t=[];let n,s=this.getPoint(0),r=0;t.push(0);for(let a=1;a<=e;a++)n=this.getPoint(a/e),r+=n.distanceTo(s),t.push(r),s=n;return this.cacheArcLengths=t,t}updateArcLengths(){this.needsUpdate=!0,this.getLengths()}getUtoTmapping(e,t=null){const n=this.getLengths();let s=0;const r=n.length;let a;t?a=t:a=e*n[r-1];let o=0,l=r-1,c;for(;o<=l;)if(s=Math.floor(o+(l-o)/2),c=n[s]-a,c<0)o=s+1;else if(c>0)l=s-1;else{l=s;break}if(s=l,n[s]===a)return s/(r-1);const h=n[s],d=n[s+1]-h,f=(a-h)/d;return(s+f)/(r-1)}getTangent(e,t){let s=e-1e-4,r=e+1e-4;s<0&&(s=0),r>1&&(r=1);const a=this.getPoint(s),o=this.getPoint(r),l=t||(a.isVector2?new re:new D);return l.copy(o).sub(a).normalize(),l}getTangentAt(e,t){const n=this.getUtoTmapping(e);return this.getTangent(n,t)}computeFrenetFrames(e,t=!1){const n=new D,s=[],r=[],a=[],o=new D,l=new Ye;for(let f=0;f<=e;f++){const m=f/e;s[f]=this.getTangentAt(m,new D)}r[0]=new D,a[0]=new D;let c=Number.MAX_VALUE;const h=Math.abs(s[0].x),u=Math.abs(s[0].y),d=Math.abs(s[0].z);h<=c&&(c=h,n.set(1,0,0)),u<=c&&(c=u,n.set(0,1,0)),d<=c&&n.set(0,0,1),o.crossVectors(s[0],n).normalize(),r[0].crossVectors(s[0],o),a[0].crossVectors(s[0],r[0]);for(let f=1;f<=e;f++){if(r[f]=r[f-1].clone(),a[f]=a[f-1].clone(),o.crossVectors(s[f-1],s[f]),o.length()>Number.EPSILON){o.normalize();const m=Math.acos(it(s[f-1].dot(s[f]),-1,1));r[f].applyMatrix4(l.makeRotationAxis(o,m))}a[f].crossVectors(s[f],r[f])}if(t===!0){let f=Math.acos(it(r[0].dot(r[e]),-1,1));f/=e,s[0].dot(o.crossVectors(r[0],r[e]))>0&&(f=-f);for(let m=1;m<=e;m++)r[m].applyMatrix4(l.makeRotationAxis(s[m],f*m)),a[m].crossVectors(s[m],r[m])}return{tangents:s,normals:r,binormals:a}}clone(){return new this.constructor().copy(this)}copy(e){return this.arcLengthDivisions=e.arcLengthDivisions,this.cacheArcLengths=null,this}toJSON(){const e={metadata:{version:4.7,type:"Curve",generator:"Curve.toJSON"}};return e.arcLengthDivisions=this.arcLengthDivisions,e.type=this.type,e}fromJSON(e){return this.arcLengthDivisions=e.arcLengthDivisions,this.cacheArcLengths=null,this}}class Ju extends Ei{constructor(e=0,t=0,n=1,s=1,r=0,a=Math.PI*2,o=!1,l=0){super(),this.isEllipseCurve=!0,this.type="EllipseCurve",this.aX=e,this.aY=t,this.xRadius=n,this.yRadius=s,this.aStartAngle=r,this.aEndAngle=a,this.aClockwise=o,this.aRotation=l}getPoint(e,t=new re){const n=t,s=Math.PI*2;let r=this.aEndAngle-this.aStartAngle;const a=Math.abs(r)<Number.EPSILON;for(;r<0;)r+=s;for(;r>s;)r-=s;r<Number.EPSILON&&(a?r=0:r=s),this.aClockwise===!0&&!a&&(r===s?r=-s:r=r-s);const o=this.aStartAngle+e*r;let l=this.aX+this.xRadius*Math.cos(o),c=this.aY+this.yRadius*Math.sin(o);if(this.aRotation!==0){const h=Math.cos(this.aRotation),u=Math.sin(this.aRotation),d=l-this.aX,f=c-this.aY;l=d*h-f*u+this.aX,c=d*u+f*h+this.aY}return n.set(l,c)}copy(e){return super.copy(e),this.aX=e.aX,this.aY=e.aY,this.xRadius=e.xRadius,this.yRadius=e.yRadius,this.aStartAngle=e.aStartAngle,this.aEndAngle=e.aEndAngle,this.aClockwise=e.aClockwise,this.aRotation=e.aRotation,this}toJSON(){const e=super.toJSON();return e.aX=this.aX,e.aY=this.aY,e.xRadius=this.xRadius,e.yRadius=this.yRadius,e.aStartAngle=this.aStartAngle,e.aEndAngle=this.aEndAngle,e.aClockwise=this.aClockwise,e.aRotation=this.aRotation,e}fromJSON(e){return super.fromJSON(e),this.aX=e.aX,this.aY=e.aY,this.xRadius=e.xRadius,this.yRadius=e.yRadius,this.aStartAngle=e.aStartAngle,this.aEndAngle=e.aEndAngle,this.aClockwise=e.aClockwise,this.aRotation=e.aRotation,this}}class Fv extends Ju{constructor(e,t,n,s,r,a){super(e,t,n,n,s,r,a),this.isArcCurve=!0,this.type="ArcCurve"}}function Zu(){let i=0,e=0,t=0,n=0;function s(r,a,o,l){i=r,e=o,t=-3*r+3*a-2*o-l,n=2*r-2*a+o+l}return{initCatmullRom:function(r,a,o,l,c){s(a,o,c*(o-r),c*(l-a))},initNonuniformCatmullRom:function(r,a,o,l,c,h,u){let d=(a-r)/c-(o-r)/(c+h)+(o-a)/h,f=(o-a)/h-(l-a)/(h+u)+(l-o)/u;d*=h,f*=h,s(a,o,d,f)},calc:function(r){const a=r*r,o=a*r;return i+e*r+t*a+n*o}}}const Nf=new D,If=new D,Fc=new Zu,Uc=new Zu,Oc=new Zu;class Uv extends Ei{constructor(e=[],t=!1,n="centripetal",s=.5){super(),this.isCatmullRomCurve3=!0,this.type="CatmullRomCurve3",this.points=e,this.closed=t,this.curveType=n,this.tension=s}getPoint(e,t=new D){const n=t,s=this.points,r=s.length,a=(r-(this.closed?0:1))*e;let o=Math.floor(a),l=a-o;this.closed?o+=o>0?0:(Math.floor(Math.abs(o)/r)+1)*r:l===0&&o===r-1&&(o=r-2,l=1);let c,h;this.closed||o>0?c=s[(o-1)%r]:(If.subVectors(s[0],s[1]).add(s[0]),c=If);const u=s[o%r],d=s[(o+1)%r];if(this.closed||o+2<r?h=s[(o+2)%r]:(Nf.subVectors(s[r-1],s[r-2]).add(s[r-1]),h=Nf),this.curveType==="centripetal"||this.curveType==="chordal"){const f=this.curveType==="chordal"?.5:.25;let m=Math.pow(c.distanceToSquared(u),f),b=Math.pow(u.distanceToSquared(d),f),g=Math.pow(d.distanceToSquared(h),f);b<1e-4&&(b=1),m<1e-4&&(m=b),g<1e-4&&(g=b),Fc.initNonuniformCatmullRom(c.x,u.x,d.x,h.x,m,b,g),Uc.initNonuniformCatmullRom(c.y,u.y,d.y,h.y,m,b,g),Oc.initNonuniformCatmullRom(c.z,u.z,d.z,h.z,m,b,g)}else this.curveType==="catmullrom"&&(Fc.initCatmullRom(c.x,u.x,d.x,h.x,this.tension),Uc.initCatmullRom(c.y,u.y,d.y,h.y,this.tension),Oc.initCatmullRom(c.z,u.z,d.z,h.z,this.tension));return n.set(Fc.calc(l),Uc.calc(l),Oc.calc(l)),n}copy(e){super.copy(e),this.points=[];for(let t=0,n=e.points.length;t<n;t++){const s=e.points[t];this.points.push(s.clone())}return this.closed=e.closed,this.curveType=e.curveType,this.tension=e.tension,this}toJSON(){const e=super.toJSON();e.points=[];for(let t=0,n=this.points.length;t<n;t++){const s=this.points[t];e.points.push(s.toArray())}return e.closed=this.closed,e.curveType=this.curveType,e.tension=this.tension,e}fromJSON(e){super.fromJSON(e),this.points=[];for(let t=0,n=e.points.length;t<n;t++){const s=e.points[t];this.points.push(new D().fromArray(s))}return this.closed=e.closed,this.curveType=e.curveType,this.tension=e.tension,this}}function Ff(i,e,t,n,s){const r=(n-e)*.5,a=(s-t)*.5,o=i*i,l=i*o;return(2*t-2*n+r+a)*l+(-3*t+3*n-2*r-a)*o+r*i+t}function Ov(i,e){const t=1-i;return t*t*e}function kv(i,e){return 2*(1-i)*i*e}function Bv(i,e){return i*i*e}function Ra(i,e,t,n){return Ov(i,e)+kv(i,t)+Bv(i,n)}function zv(i,e){const t=1-i;return t*t*t*e}function Gv(i,e){const t=1-i;return 3*t*t*i*e}function Hv(i,e){return 3*(1-i)*i*i*e}function Vv(i,e){return i*i*i*e}function Ca(i,e,t,n,s){return zv(i,e)+Gv(i,t)+Hv(i,n)+Vv(i,s)}class p0 extends Ei{constructor(e=new re,t=new re,n=new re,s=new re){super(),this.isCubicBezierCurve=!0,this.type="CubicBezierCurve",this.v0=e,this.v1=t,this.v2=n,this.v3=s}getPoint(e,t=new re){const n=t,s=this.v0,r=this.v1,a=this.v2,o=this.v3;return n.set(Ca(e,s.x,r.x,a.x,o.x),Ca(e,s.y,r.y,a.y,o.y)),n}copy(e){return super.copy(e),this.v0.copy(e.v0),this.v1.copy(e.v1),this.v2.copy(e.v2),this.v3.copy(e.v3),this}toJSON(){const e=super.toJSON();return e.v0=this.v0.toArray(),e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e.v3=this.v3.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v0.fromArray(e.v0),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this.v3.fromArray(e.v3),this}}class Wv extends Ei{constructor(e=new D,t=new D,n=new D,s=new D){super(),this.isCubicBezierCurve3=!0,this.type="CubicBezierCurve3",this.v0=e,this.v1=t,this.v2=n,this.v3=s}getPoint(e,t=new D){const n=t,s=this.v0,r=this.v1,a=this.v2,o=this.v3;return n.set(Ca(e,s.x,r.x,a.x,o.x),Ca(e,s.y,r.y,a.y,o.y),Ca(e,s.z,r.z,a.z,o.z)),n}copy(e){return super.copy(e),this.v0.copy(e.v0),this.v1.copy(e.v1),this.v2.copy(e.v2),this.v3.copy(e.v3),this}toJSON(){const e=super.toJSON();return e.v0=this.v0.toArray(),e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e.v3=this.v3.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v0.fromArray(e.v0),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this.v3.fromArray(e.v3),this}}class m0 extends Ei{constructor(e=new re,t=new re){super(),this.isLineCurve=!0,this.type="LineCurve",this.v1=e,this.v2=t}getPoint(e,t=new re){const n=t;return e===1?n.copy(this.v2):(n.copy(this.v2).sub(this.v1),n.multiplyScalar(e).add(this.v1)),n}getPointAt(e,t){return this.getPoint(e,t)}getTangent(e,t=new re){return t.subVectors(this.v2,this.v1).normalize()}getTangentAt(e,t){return this.getTangent(e,t)}copy(e){return super.copy(e),this.v1.copy(e.v1),this.v2.copy(e.v2),this}toJSON(){const e=super.toJSON();return e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this}}class qv extends Ei{constructor(e=new D,t=new D){super(),this.isLineCurve3=!0,this.type="LineCurve3",this.v1=e,this.v2=t}getPoint(e,t=new D){const n=t;return e===1?n.copy(this.v2):(n.copy(this.v2).sub(this.v1),n.multiplyScalar(e).add(this.v1)),n}getPointAt(e,t){return this.getPoint(e,t)}getTangent(e,t=new D){return t.subVectors(this.v2,this.v1).normalize()}getTangentAt(e,t){return this.getTangent(e,t)}copy(e){return super.copy(e),this.v1.copy(e.v1),this.v2.copy(e.v2),this}toJSON(){const e=super.toJSON();return e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this}}class g0 extends Ei{constructor(e=new re,t=new re,n=new re){super(),this.isQuadraticBezierCurve=!0,this.type="QuadraticBezierCurve",this.v0=e,this.v1=t,this.v2=n}getPoint(e,t=new re){const n=t,s=this.v0,r=this.v1,a=this.v2;return n.set(Ra(e,s.x,r.x,a.x),Ra(e,s.y,r.y,a.y)),n}copy(e){return super.copy(e),this.v0.copy(e.v0),this.v1.copy(e.v1),this.v2.copy(e.v2),this}toJSON(){const e=super.toJSON();return e.v0=this.v0.toArray(),e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v0.fromArray(e.v0),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this}}class Xv extends Ei{constructor(e=new D,t=new D,n=new D){super(),this.isQuadraticBezierCurve3=!0,this.type="QuadraticBezierCurve3",this.v0=e,this.v1=t,this.v2=n}getPoint(e,t=new D){const n=t,s=this.v0,r=this.v1,a=this.v2;return n.set(Ra(e,s.x,r.x,a.x),Ra(e,s.y,r.y,a.y),Ra(e,s.z,r.z,a.z)),n}copy(e){return super.copy(e),this.v0.copy(e.v0),this.v1.copy(e.v1),this.v2.copy(e.v2),this}toJSON(){const e=super.toJSON();return e.v0=this.v0.toArray(),e.v1=this.v1.toArray(),e.v2=this.v2.toArray(),e}fromJSON(e){return super.fromJSON(e),this.v0.fromArray(e.v0),this.v1.fromArray(e.v1),this.v2.fromArray(e.v2),this}}class b0 extends Ei{constructor(e=[]){super(),this.isSplineCurve=!0,this.type="SplineCurve",this.points=e}getPoint(e,t=new re){const n=t,s=this.points,r=(s.length-1)*e,a=Math.floor(r),o=r-a,l=s[a===0?a:a-1],c=s[a],h=s[a>s.length-2?s.length-1:a+1],u=s[a>s.length-3?s.length-1:a+2];return n.set(Ff(o,l.x,c.x,h.x,u.x),Ff(o,l.y,c.y,h.y,u.y)),n}copy(e){super.copy(e),this.points=[];for(let t=0,n=e.points.length;t<n;t++){const s=e.points[t];this.points.push(s.clone())}return this}toJSON(){const e=super.toJSON();e.points=[];for(let t=0,n=this.points.length;t<n;t++){const s=this.points[t];e.points.push(s.toArray())}return e}fromJSON(e){super.fromJSON(e),this.points=[];for(let t=0,n=e.points.length;t<n;t++){const s=e.points[t];this.points.push(new re().fromArray(s))}return this}}var iu=Object.freeze({__proto__:null,ArcCurve:Fv,CatmullRomCurve3:Uv,CubicBezierCurve:p0,CubicBezierCurve3:Wv,EllipseCurve:Ju,LineCurve:m0,LineCurve3:qv,QuadraticBezierCurve:g0,QuadraticBezierCurve3:Xv,SplineCurve:b0});class jv extends Ei{constructor(){super(),this.type="CurvePath",this.curves=[],this.autoClose=!1,this.cacheLengths=null}add(e){this.curves.push(e)}closePath(){const e=this.curves[0].getPoint(0),t=this.curves[this.curves.length-1].getPoint(1);if(!e.equals(t)){const n=e.isVector2===!0?"LineCurve":"LineCurve3";this.curves.push(new iu[n](t,e))}return this}getPoint(e,t){const n=e*this.getLength(),s=this.getCurveLengths();let r=0;for(;r<s.length;){if(s[r]>=n){const a=s[r]-n,o=this.curves[r],l=o.getLength(),c=l===0?0:1-a/l;return o.getPointAt(c,t)}r++}return null}getLength(){const e=this.getCurveLengths();return e[e.length-1]}updateArcLengths(){this.needsUpdate=!0,this.cacheLengths=null,this.getCurveLengths()}getCurveLengths(){if(this.cacheLengths&&this.cacheLengths.length===this.curves.length)return this.cacheLengths;const e=[];let t=0;for(let n=0,s=this.curves.length;n<s;n++)t+=this.curves[n].getLength(),e.push(t);return this.cacheLengths=e,e}getSpacedPoints(e=40){const t=[];for(let n=0;n<=e;n++)t.push(this.getPoint(n/e));return this.autoClose&&t.push(t[0]),t}getPoints(e=12){const t=[];let n;for(let s=0,r=this.curves;s<r.length;s++){const a=r[s],o=a.isEllipseCurve?e*2:a.isLineCurve||a.isLineCurve3?1:a.isSplineCurve?e*a.points.length:e,l=a.getPoints(o);for(let c=0;c<l.length;c++){const h=l[c];n&&n.equals(h)||(t.push(h),n=h)}}return this.autoClose&&t.length>1&&!t[t.length-1].equals(t[0])&&t.push(t[0]),t}copy(e){super.copy(e),this.curves=[];for(let t=0,n=e.curves.length;t<n;t++){const s=e.curves[t];this.curves.push(s.clone())}return this.autoClose=e.autoClose,this.cacheLengths=null,this}toJSON(){const e=super.toJSON();e.autoClose=this.autoClose,e.curves=[];for(let t=0,n=this.curves.length;t<n;t++){const s=this.curves[t];e.curves.push(s.toJSON())}return e}fromJSON(e){super.fromJSON(e),this.autoClose=e.autoClose,this.curves=[];for(let t=0,n=e.curves.length;t<n;t++){const s=e.curves[t];this.curves.push(new iu[s.type]().fromJSON(s))}return this.cacheLengths=null,this}}class Uf extends jv{constructor(e){super(),this.type="Path",this.currentPoint=new re,e&&this.setFromPoints(e)}setFromPoints(e){this.moveTo(e[0].x,e[0].y);for(let t=1,n=e.length;t<n;t++)this.lineTo(e[t].x,e[t].y);return this}moveTo(e,t){return this.currentPoint.set(e,t),this}lineTo(e,t){const n=new m0(this.currentPoint.clone(),new re(e,t));return this.curves.push(n),this.currentPoint.set(e,t),this}quadraticCurveTo(e,t,n,s){const r=new g0(this.currentPoint.clone(),new re(e,t),new re(n,s));return this.curves.push(r),this.currentPoint.set(n,s),this}bezierCurveTo(e,t,n,s,r,a){const o=new p0(this.currentPoint.clone(),new re(e,t),new re(n,s),new re(r,a));return this.curves.push(o),this.currentPoint.set(r,a),this}splineThru(e){const t=[this.currentPoint.clone()].concat(e),n=new b0(t);return this.curves.push(n),this.currentPoint.copy(e[e.length-1]),this}arc(e,t,n,s,r,a){const o=this.currentPoint.x,l=this.currentPoint.y;return this.absarc(e+o,t+l,n,s,r,a),this}absarc(e,t,n,s,r,a){return this.absellipse(e,t,n,n,s,r,a),this}ellipse(e,t,n,s,r,a,o,l){const c=this.currentPoint.x,h=this.currentPoint.y;return this.absellipse(e+c,t+h,n,s,r,a,o,l),this}absellipse(e,t,n,s,r,a,o,l){const c=new Ju(e,t,n,s,r,a,o,l);if(this.curves.length>0){const u=c.getPoint(0);u.equals(this.currentPoint)||this.lineTo(u.x,u.y)}this.curves.push(c);const h=c.getPoint(1);return this.currentPoint.copy(h),this}copy(e){return super.copy(e),this.currentPoint.copy(e.currentPoint),this}toJSON(){const e=super.toJSON();return e.currentPoint=this.currentPoint.toArray(),e}fromJSON(e){return super.fromJSON(e),this.currentPoint.fromArray(e.currentPoint),this}}class Kv extends Uf{constructor(e){super(e),this.uuid=ci(),this.type="Shape",this.holes=[]}getPointsHoles(e){const t=[];for(let n=0,s=this.holes.length;n<s;n++)t[n]=this.holes[n].getPoints(e);return t}extractPoints(e){return{shape:this.getPoints(e),holes:this.getPointsHoles(e)}}copy(e){super.copy(e),this.holes=[];for(let t=0,n=e.holes.length;t<n;t++){const s=e.holes[t];this.holes.push(s.clone())}return this}toJSON(){const e=super.toJSON();e.uuid=this.uuid,e.holes=[];for(let t=0,n=this.holes.length;t<n;t++){const s=this.holes[t];e.holes.push(s.toJSON())}return e}fromJSON(e){super.fromJSON(e),this.uuid=e.uuid,this.holes=[];for(let t=0,n=e.holes.length;t<n;t++){const s=e.holes[t];this.holes.push(new Uf().fromJSON(s))}return this}}function $v(i,e,t=2){const n=e&&e.length,s=n?e[0]*t:i.length;let r=v0(i,0,s,t,!0);const a=[];if(!r||r.next===r.prev)return a;let o,l,c;if(n&&(r=e_(i,e,r,t)),i.length>80*t){o=i[0],l=i[1];let h=o,u=l;for(let d=t;d<s;d+=t){const f=i[d],m=i[d+1];f<o&&(o=f),m<l&&(l=m),f>h&&(h=f),m>u&&(u=m)}c=Math.max(h-o,u-l),c=c!==0?32767/c:0}return Ka(r,a,t,o,l,c,0),a}function v0(i,e,t,n,s){let r;if(s===u_(i,e,t,n)>0)for(let a=e;a<t;a+=n)r=Of(a/n|0,i[a],i[a+1],r);else for(let a=t-n;a>=e;a-=n)r=Of(a/n|0,i[a],i[a+1],r);return r&&Ir(r,r.next)&&(Ya(r),r=r.next),r}function Gs(i,e){if(!i)return i;e||(e=i);let t=i,n;do if(n=!1,!t.steiner&&(Ir(t,t.next)||Ft(t.prev,t,t.next)===0)){if(Ya(t),t=e=t.prev,t===t.next)break;n=!0}else t=t.next;while(n||t!==e);return e}function Ka(i,e,t,n,s,r,a){if(!i)return;!a&&r&&r_(i,n,s,r);let o=i;for(;i.prev!==i.next;){const l=i.prev,c=i.next;if(r?Jv(i,n,s,r):Yv(i)){e.push(l.i,i.i,c.i),Ya(i),i=c.next,o=c.next;continue}if(i=c,i===o){a?a===1?(i=Zv(Gs(i),e),Ka(i,e,t,n,s,r,2)):a===2&&Qv(i,e,t,n,s,r):Ka(Gs(i),e,t,n,s,r,1);break}}}function Yv(i){const e=i.prev,t=i,n=i.next;if(Ft(e,t,n)>=0)return!1;const s=e.x,r=t.x,a=n.x,o=e.y,l=t.y,c=n.y,h=Math.min(s,r,a),u=Math.min(o,l,c),d=Math.max(s,r,a),f=Math.max(o,l,c);let m=n.next;for(;m!==e;){if(m.x>=h&&m.x<=d&&m.y>=u&&m.y<=f&&pa(s,o,r,l,a,c,m.x,m.y)&&Ft(m.prev,m,m.next)>=0)return!1;m=m.next}return!0}function Jv(i,e,t,n){const s=i.prev,r=i,a=i.next;if(Ft(s,r,a)>=0)return!1;const o=s.x,l=r.x,c=a.x,h=s.y,u=r.y,d=a.y,f=Math.min(o,l,c),m=Math.min(h,u,d),b=Math.max(o,l,c),g=Math.max(h,u,d),p=su(f,m,e,t,n),x=su(b,g,e,t,n);let y=i.prevZ,v=i.nextZ;for(;y&&y.z>=p&&v&&v.z<=x;){if(y.x>=f&&y.x<=b&&y.y>=m&&y.y<=g&&y!==s&&y!==a&&pa(o,h,l,u,c,d,y.x,y.y)&&Ft(y.prev,y,y.next)>=0||(y=y.prevZ,v.x>=f&&v.x<=b&&v.y>=m&&v.y<=g&&v!==s&&v!==a&&pa(o,h,l,u,c,d,v.x,v.y)&&Ft(v.prev,v,v.next)>=0))return!1;v=v.nextZ}for(;y&&y.z>=p;){if(y.x>=f&&y.x<=b&&y.y>=m&&y.y<=g&&y!==s&&y!==a&&pa(o,h,l,u,c,d,y.x,y.y)&&Ft(y.prev,y,y.next)>=0)return!1;y=y.prevZ}for(;v&&v.z<=x;){if(v.x>=f&&v.x<=b&&v.y>=m&&v.y<=g&&v!==s&&v!==a&&pa(o,h,l,u,c,d,v.x,v.y)&&Ft(v.prev,v,v.next)>=0)return!1;v=v.nextZ}return!0}function Zv(i,e){let t=i;do{const n=t.prev,s=t.next.next;!Ir(n,s)&&x0(n,t,t.next,s)&&$a(n,s)&&$a(s,n)&&(e.push(n.i,t.i,s.i),Ya(t),Ya(t.next),t=i=s),t=t.next}while(t!==i);return Gs(t)}function Qv(i,e,t,n,s,r){let a=i;do{let o=a.next.next;for(;o!==a.prev;){if(a.i!==o.i&&l_(a,o)){let l=y0(a,o);a=Gs(a,a.next),l=Gs(l,l.next),Ka(a,e,t,n,s,r,0),Ka(l,e,t,n,s,r,0);return}o=o.next}a=a.next}while(a!==i)}function e_(i,e,t,n){const s=[];for(let r=0,a=e.length;r<a;r++){const o=e[r]*n,l=r<a-1?e[r+1]*n:i.length,c=v0(i,o,l,n,!1);c===c.next&&(c.steiner=!0),s.push(o_(c))}s.sort(t_);for(let r=0;r<s.length;r++)t=n_(s[r],t);return t}function t_(i,e){let t=i.x-e.x;if(t===0&&(t=i.y-e.y,t===0)){const n=(i.next.y-i.y)/(i.next.x-i.x),s=(e.next.y-e.y)/(e.next.x-e.x);t=n-s}return t}function n_(i,e){const t=i_(i,e);if(!t)return e;const n=y0(t,i);return Gs(n,n.next),Gs(t,t.next)}function i_(i,e){let t=e;const n=i.x,s=i.y;let r=-1/0,a;if(Ir(i,t))return t;do{if(Ir(i,t.next))return t.next;if(s<=t.y&&s>=t.next.y&&t.next.y!==t.y){const u=t.x+(s-t.y)*(t.next.x-t.x)/(t.next.y-t.y);if(u<=n&&u>r&&(r=u,a=t.x<t.next.x?t:t.next,u===n))return a}t=t.next}while(t!==e);if(!a)return null;const o=a,l=a.x,c=a.y;let h=1/0;t=a;do{if(n>=t.x&&t.x>=l&&n!==t.x&&_0(s<c?n:r,s,l,c,s<c?r:n,s,t.x,t.y)){const u=Math.abs(s-t.y)/(n-t.x);$a(t,i)&&(u<h||u===h&&(t.x>a.x||t.x===a.x&&s_(a,t)))&&(a=t,h=u)}t=t.next}while(t!==o);return a}function s_(i,e){return Ft(i.prev,i,e.prev)<0&&Ft(e.next,i,i.next)<0}function r_(i,e,t,n){let s=i;do s.z===0&&(s.z=su(s.x,s.y,e,t,n)),s.prevZ=s.prev,s.nextZ=s.next,s=s.next;while(s!==i);s.prevZ.nextZ=null,s.prevZ=null,a_(s)}function a_(i){let e,t=1;do{let n=i,s;i=null;let r=null;for(e=0;n;){e++;let a=n,o=0;for(let c=0;c<t&&(o++,a=a.nextZ,!!a);c++);let l=t;for(;o>0||l>0&&a;)o!==0&&(l===0||!a||n.z<=a.z)?(s=n,n=n.nextZ,o--):(s=a,a=a.nextZ,l--),r?r.nextZ=s:i=s,s.prevZ=r,r=s;n=a}r.nextZ=null,t*=2}while(e>1);return i}function su(i,e,t,n,s){return i=(i-t)*s|0,e=(e-n)*s|0,i=(i|i<<8)&16711935,i=(i|i<<4)&252645135,i=(i|i<<2)&858993459,i=(i|i<<1)&1431655765,e=(e|e<<8)&16711935,e=(e|e<<4)&252645135,e=(e|e<<2)&858993459,e=(e|e<<1)&1431655765,i|e<<1}function o_(i){let e=i,t=i;do(e.x<t.x||e.x===t.x&&e.y<t.y)&&(t=e),e=e.next;while(e!==i);return t}function _0(i,e,t,n,s,r,a,o){return(s-a)*(e-o)>=(i-a)*(r-o)&&(i-a)*(n-o)>=(t-a)*(e-o)&&(t-a)*(r-o)>=(s-a)*(n-o)}function pa(i,e,t,n,s,r,a,o){return!(i===a&&e===o)&&_0(i,e,t,n,s,r,a,o)}function l_(i,e){return i.next.i!==e.i&&i.prev.i!==e.i&&!c_(i,e)&&($a(i,e)&&$a(e,i)&&h_(i,e)&&(Ft(i.prev,i,e.prev)||Ft(i,e.prev,e))||Ir(i,e)&&Ft(i.prev,i,i.next)>0&&Ft(e.prev,e,e.next)>0)}function Ft(i,e,t){return(e.y-i.y)*(t.x-e.x)-(e.x-i.x)*(t.y-e.y)}function Ir(i,e){return i.x===e.x&&i.y===e.y}function x0(i,e,t,n){const s=Oo(Ft(i,e,t)),r=Oo(Ft(i,e,n)),a=Oo(Ft(t,n,i)),o=Oo(Ft(t,n,e));return!!(s!==r&&a!==o||s===0&&Uo(i,t,e)||r===0&&Uo(i,n,e)||a===0&&Uo(t,i,n)||o===0&&Uo(t,e,n))}function Uo(i,e,t){return e.x<=Math.max(i.x,t.x)&&e.x>=Math.min(i.x,t.x)&&e.y<=Math.max(i.y,t.y)&&e.y>=Math.min(i.y,t.y)}function Oo(i){return i>0?1:i<0?-1:0}function c_(i,e){let t=i;do{if(t.i!==i.i&&t.next.i!==i.i&&t.i!==e.i&&t.next.i!==e.i&&x0(t,t.next,i,e))return!0;t=t.next}while(t!==i);return!1}function $a(i,e){return Ft(i.prev,i,i.next)<0?Ft(i,e,i.next)>=0&&Ft(i,i.prev,e)>=0:Ft(i,e,i.prev)<0||Ft(i,i.next,e)<0}function h_(i,e){let t=i,n=!1;const s=(i.x+e.x)/2,r=(i.y+e.y)/2;do t.y>r!=t.next.y>r&&t.next.y!==t.y&&s<(t.next.x-t.x)*(r-t.y)/(t.next.y-t.y)+t.x&&(n=!n),t=t.next;while(t!==i);return n}function y0(i,e){const t=ru(i.i,i.x,i.y),n=ru(e.i,e.x,e.y),s=i.next,r=e.prev;return i.next=e,e.prev=i,t.next=s,s.prev=t,n.next=t,t.prev=n,r.next=n,n.prev=r,n}function Of(i,e,t,n){const s=ru(i,e,t);return n?(s.next=n.next,s.prev=n,n.next.prev=s,n.next=s):(s.prev=s,s.next=s),s}function Ya(i){i.next.prev=i.prev,i.prev.next=i.next,i.prevZ&&(i.prevZ.nextZ=i.nextZ),i.nextZ&&(i.nextZ.prevZ=i.prevZ)}function ru(i,e,t){return{i,x:e,y:t,prev:null,next:null,z:0,prevZ:null,nextZ:null,steiner:!1}}function u_(i,e,t,n){let s=0;for(let r=e,a=t-n;r<t;r+=n)s+=(i[a]-i[r])*(i[r+1]+i[a+1]),a=r;return s}class d_{static triangulate(e,t,n=2){return $v(e,t,n)}}class vr{static area(e){const t=e.length;let n=0;for(let s=t-1,r=0;r<t;s=r++)n+=e[s].x*e[r].y-e[r].x*e[s].y;return n*.5}static isClockWise(e){return vr.area(e)<0}static triangulateShape(e,t){const n=[],s=[],r=[];kf(e),Bf(n,e);let a=e.length;t.forEach(kf);for(let l=0;l<t.length;l++)s.push(a),a+=t[l].length,Bf(n,t[l]);const o=d_.triangulate(n,s);for(let l=0;l<o.length;l+=3)r.push(o.slice(l,l+3));return r}}function kf(i){const e=i.length;e>2&&i[e-1].equals(i[0])&&i.pop()}function Bf(i,e){for(let t=0;t<e.length;t++)i.push(e[t].x),i.push(e[t].y)}class S0 extends Gt{constructor(e=new Kv([new re(.5,.5),new re(-.5,.5),new re(-.5,-.5),new re(.5,-.5)]),t={}){super(),this.type="ExtrudeGeometry",this.parameters={shapes:e,options:t},e=Array.isArray(e)?e:[e];const n=this,s=[],r=[];for(let o=0,l=e.length;o<l;o++){const c=e[o];a(c)}this.setAttribute("position",new xt(s,3)),this.setAttribute("uv",new xt(r,2)),this.computeVertexNormals();function a(o){const l=[],c=t.curveSegments!==void 0?t.curveSegments:12,h=t.steps!==void 0?t.steps:1,u=t.depth!==void 0?t.depth:1;let d=t.bevelEnabled!==void 0?t.bevelEnabled:!0,f=t.bevelThickness!==void 0?t.bevelThickness:.2,m=t.bevelSize!==void 0?t.bevelSize:f-.1,b=t.bevelOffset!==void 0?t.bevelOffset:0,g=t.bevelSegments!==void 0?t.bevelSegments:3;const p=t.extrudePath,x=t.UVGenerator!==void 0?t.UVGenerator:f_;let y,v=!1,M,w,_,S;if(p){y=p.getSpacedPoints(h),v=!0,d=!1;const $=p.isCatmullRomCurve3?p.closed:!1;M=p.computeFrenetFrames(h,$),w=new D,_=new D,S=new D}d||(g=0,f=0,m=0,b=0);const L=o.extractPoints(c);let A=L.shape;const R=L.holes;if(!vr.isClockWise(A)){A=A.reverse();for(let $=0,ae=R.length;$<ae;$++){const oe=R[$];vr.isClockWise(oe)&&(R[$]=oe.reverse())}}function I($){const oe=10000000000000001e-36;let _e=$[0];for(let ue=1;ue<=$.length;ue++){const je=ue%$.length,Ie=$[je],Ze=Ie.x-_e.x,tt=Ie.y-_e.y,lt=Ze*Ze+tt*tt,O=Math.max(Math.abs(Ie.x),Math.abs(Ie.y),Math.abs(_e.x),Math.abs(_e.y)),mt=oe*O*O;if(lt<=mt){$.splice(je,1),ue--;continue}_e=Ie}}I(A),R.forEach(I);const C=R.length,U=A;for(let $=0;$<C;$++){const ae=R[$];A=A.concat(ae)}function B($,ae,oe){return ae||Ke("ExtrudeGeometry: vec does not exist"),$.clone().addScaledVector(ae,oe)}const H=A.length;function J($,ae,oe){let _e,ue,je;const Ie=$.x-ae.x,Ze=$.y-ae.y,tt=oe.x-$.x,lt=oe.y-$.y,O=Ie*Ie+Ze*Ze,mt=Ie*lt-Ze*tt;if(Math.abs(mt)>Number.EPSILON){const Je=Math.sqrt(O),gt=Math.sqrt(tt*tt+lt*lt),ye=ae.x-Ze/Je,At=ae.y+Ie/Je,ze=oe.x-lt/gt,Xe=oe.y+tt/gt,P=((ze-ye)*lt-(Xe-At)*tt)/(Ie*lt-Ze*tt);_e=ye+Ie*P-$.x,ue=At+Ze*P-$.y;const T=_e*_e+ue*ue;if(T<=2)return new re(_e,ue);je=Math.sqrt(T/2)}else{let Je=!1;Ie>Number.EPSILON?tt>Number.EPSILON&&(Je=!0):Ie<-Number.EPSILON?tt<-Number.EPSILON&&(Je=!0):Math.sign(Ze)===Math.sign(lt)&&(Je=!0),Je?(_e=-Ze,ue=Ie,je=Math.sqrt(O)):(_e=Ie,ue=Ze,je=Math.sqrt(O/2))}return new re(_e/je,ue/je)}const G=[];for(let $=0,ae=U.length,oe=ae-1,_e=$+1;$<ae;$++,oe++,_e++)oe===ae&&(oe=0),_e===ae&&(_e=0),G[$]=J(U[$],U[oe],U[_e]);const j=[];let Y,pe=G.concat();for(let $=0,ae=C;$<ae;$++){const oe=R[$];Y=[];for(let _e=0,ue=oe.length,je=ue-1,Ie=_e+1;_e<ue;_e++,je++,Ie++)je===ue&&(je=0),Ie===ue&&(Ie=0),Y[_e]=J(oe[_e],oe[je],oe[Ie]);j.push(Y),pe=pe.concat(Y)}let he;if(g===0)he=vr.triangulateShape(U,R);else{const $=[],ae=[];for(let oe=0;oe<g;oe++){const _e=oe/g,ue=f*Math.cos(_e*Math.PI/2),je=m*Math.sin(_e*Math.PI/2)+b;for(let Ie=0,Ze=U.length;Ie<Ze;Ie++){const tt=B(U[Ie],G[Ie],je);me(tt.x,tt.y,-ue),_e===0&&$.push(tt)}for(let Ie=0,Ze=C;Ie<Ze;Ie++){const tt=R[Ie];Y=j[Ie];const lt=[];for(let O=0,mt=tt.length;O<mt;O++){const Je=B(tt[O],Y[O],je);me(Je.x,Je.y,-ue),_e===0&&lt.push(Je)}_e===0&&ae.push(lt)}}he=vr.triangulateShape($,ae)}const V=he.length,ce=m+b;for(let $=0;$<H;$++){const ae=d?B(A[$],pe[$],ce):A[$];v?(_.copy(M.normals[0]).multiplyScalar(ae.x),w.copy(M.binormals[0]).multiplyScalar(ae.y),S.copy(y[0]).add(_).add(w),me(S.x,S.y,S.z)):me(ae.x,ae.y,0)}for(let $=1;$<=h;$++)for(let ae=0;ae<H;ae++){const oe=d?B(A[ae],pe[ae],ce):A[ae];v?(_.copy(M.normals[$]).multiplyScalar(oe.x),w.copy(M.binormals[$]).multiplyScalar(oe.y),S.copy(y[$]).add(_).add(w),me(S.x,S.y,S.z)):me(oe.x,oe.y,u/h*$)}for(let $=g-1;$>=0;$--){const ae=$/g,oe=f*Math.cos(ae*Math.PI/2),_e=m*Math.sin(ae*Math.PI/2)+b;for(let ue=0,je=U.length;ue<je;ue++){const Ie=B(U[ue],G[ue],_e);me(Ie.x,Ie.y,u+oe)}for(let ue=0,je=R.length;ue<je;ue++){const Ie=R[ue];Y=j[ue];for(let Ze=0,tt=Ie.length;Ze<tt;Ze++){const lt=B(Ie[Ze],Y[Ze],_e);v?me(lt.x,lt.y+y[h-1].y,y[h-1].x+oe):me(lt.x,lt.y,u+oe)}}}Me(),Re();function Me(){const $=s.length/3;if(d){let ae=0,oe=H*ae;for(let _e=0;_e<V;_e++){const ue=he[_e];te(ue[2]+oe,ue[1]+oe,ue[0]+oe)}ae=h+g*2,oe=H*ae;for(let _e=0;_e<V;_e++){const ue=he[_e];te(ue[0]+oe,ue[1]+oe,ue[2]+oe)}}else{for(let ae=0;ae<V;ae++){const oe=he[ae];te(oe[2],oe[1],oe[0])}for(let ae=0;ae<V;ae++){const oe=he[ae];te(oe[0]+H*h,oe[1]+H*h,oe[2]+H*h)}}n.addGroup($,s.length/3-$,0)}function Re(){const $=s.length/3;let ae=0;de(U,ae),ae+=U.length;for(let oe=0,_e=R.length;oe<_e;oe++){const ue=R[oe];de(ue,ae),ae+=ue.length}n.addGroup($,s.length/3-$,1)}function de($,ae){let oe=$.length;for(;--oe>=0;){const _e=oe;let ue=oe-1;ue<0&&(ue=$.length-1);for(let je=0,Ie=h+g*2;je<Ie;je++){const Ze=H*je,tt=H*(je+1),lt=ae+_e+Ze,O=ae+ue+Ze,mt=ae+ue+tt,Je=ae+_e+tt;se(lt,O,mt,Je)}}}function me($,ae,oe){l.push($),l.push(ae),l.push(oe)}function te($,ae,oe){le($),le(ae),le(oe);const _e=s.length/3,ue=x.generateTopUV(n,s,_e-3,_e-2,_e-1);De(ue[0]),De(ue[1]),De(ue[2])}function se($,ae,oe,_e){le($),le(ae),le(_e),le(ae),le(oe),le(_e);const ue=s.length/3,je=x.generateSideWallUV(n,s,ue-6,ue-3,ue-2,ue-1);De(je[0]),De(je[1]),De(je[3]),De(je[1]),De(je[2]),De(je[3])}function le($){s.push(l[$*3+0]),s.push(l[$*3+1]),s.push(l[$*3+2])}function De($){r.push($.x),r.push($.y)}}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}toJSON(){const e=super.toJSON(),t=this.parameters.shapes,n=this.parameters.options;return p_(t,n,e)}static fromJSON(e,t){const n=[];for(let r=0,a=e.shapes.length;r<a;r++){const o=t[e.shapes[r]];n.push(o)}const s=e.options.extrudePath;return s!==void 0&&(e.options.extrudePath=new iu[s.type]().fromJSON(s)),new S0(n,e.options)}}const f_={generateTopUV:function(i,e,t,n,s){const r=e[t*3],a=e[t*3+1],o=e[n*3],l=e[n*3+1],c=e[s*3],h=e[s*3+1];return[new re(r,a),new re(o,l),new re(c,h)]},generateSideWallUV:function(i,e,t,n,s,r){const a=e[t*3],o=e[t*3+1],l=e[t*3+2],c=e[n*3],h=e[n*3+1],u=e[n*3+2],d=e[s*3],f=e[s*3+1],m=e[s*3+2],b=e[r*3],g=e[r*3+1],p=e[r*3+2];return Math.abs(o-h)<Math.abs(a-c)?[new re(a,1-l),new re(c,1-u),new re(d,1-m),new re(b,1-p)]:[new re(o,1-l),new re(h,1-u),new re(f,1-m),new re(g,1-p)]}};function p_(i,e,t){if(t.shapes=[],Array.isArray(i))for(let n=0,s=i.length;n<s;n++){const r=i[n];t.shapes.push(r.uuid)}else t.shapes.push(i.uuid);return t.options=Object.assign({},e),e.extrudePath!==void 0&&(t.options.extrudePath=e.extrudePath.toJSON()),t}class M0 extends Gt{constructor(e=[new re(0,-.5),new re(.5,0),new re(0,.5)],t=12,n=0,s=Math.PI*2){super(),this.type="LatheGeometry",this.parameters={points:e,segments:t,phiStart:n,phiLength:s},t=Math.floor(t),s=it(s,0,Math.PI*2);const r=[],a=[],o=[],l=[],c=[],h=1/t,u=new D,d=new re,f=new D,m=new D,b=new D;let g=0,p=0;for(let x=0;x<=e.length-1;x++)switch(x){case 0:g=e[x+1].x-e[x].x,p=e[x+1].y-e[x].y,f.x=p*1,f.y=-g,f.z=p*0,b.copy(f),f.normalize(),l.push(f.x,f.y,f.z);break;case e.length-1:b.normalize(),l.push(b.x,b.y,b.z);break;default:g=e[x+1].x-e[x].x,p=e[x+1].y-e[x].y,f.x=p*1,f.y=-g,f.z=p*0,m.copy(f),f.x+=b.x,f.y+=b.y,f.z+=b.z,f.normalize(),l.push(f.x,f.y,f.z),b.copy(m)}for(let x=0;x<=t;x++){const y=n+x*h*s,v=Math.sin(y),M=Math.cos(y);for(let w=0;w<=e.length-1;w++){u.x=e[w].x*v,u.y=e[w].y,u.z=e[w].x*M,a.push(u.x,u.y,u.z),d.x=x/t,d.y=w/(e.length-1),o.push(d.x,d.y);const _=l[3*w+0]*v,S=l[3*w+1],L=l[3*w+0]*M;c.push(_,S,L)}}for(let x=0;x<t;x++)for(let y=0;y<e.length-1;y++){const v=y+x*e.length,M=v,w=v+e.length,_=v+e.length+1,S=v+1;r.push(M,w,S),r.push(_,S,w)}this.setIndex(r),this.setAttribute("position",new xt(a,3)),this.setAttribute("uv",new xt(o,2)),this.setAttribute("normal",new xt(c,3))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new M0(e.points,e.segments,e.phiStart,e.phiLength)}}class Jn extends Gt{constructor(e=1,t=1,n=1,s=1){super(),this.type="PlaneGeometry",this.parameters={width:e,height:t,widthSegments:n,heightSegments:s};const r=e/2,a=t/2,o=Math.floor(n),l=Math.floor(s),c=o+1,h=l+1,u=e/o,d=t/l,f=[],m=[],b=[],g=[];for(let p=0;p<h;p++){const x=p*d-a;for(let y=0;y<c;y++){const v=y*u-r;m.push(v,-x,0),b.push(0,0,1),g.push(y/o),g.push(1-p/l)}}for(let p=0;p<l;p++)for(let x=0;x<o;x++){const y=x+c*p,v=x+c*(p+1),M=x+1+c*(p+1),w=x+1+c*p;f.push(y,v,w),f.push(v,M,w)}this.setIndex(f),this.setAttribute("position",new xt(m,3)),this.setAttribute("normal",new xt(b,3)),this.setAttribute("uv",new xt(g,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Jn(e.width,e.height,e.widthSegments,e.heightSegments)}}class Wl extends Gt{constructor(e=.5,t=1,n=32,s=1,r=0,a=Math.PI*2){super(),this.type="RingGeometry",this.parameters={innerRadius:e,outerRadius:t,thetaSegments:n,phiSegments:s,thetaStart:r,thetaLength:a},n=Math.max(3,n),s=Math.max(1,s);const o=[],l=[],c=[],h=[];let u=e;const d=(t-e)/s,f=new D,m=new re;for(let b=0;b<=s;b++){for(let g=0;g<=n;g++){const p=r+g/n*a;f.x=u*Math.cos(p),f.y=u*Math.sin(p),l.push(f.x,f.y,f.z),c.push(0,0,1),m.x=(f.x/t+1)/2,m.y=(f.y/t+1)/2,h.push(m.x,m.y)}u+=d}for(let b=0;b<s;b++){const g=b*(n+1);for(let p=0;p<n;p++){const x=p+g,y=x,v=x+n+1,M=x+n+2,w=x+1;o.push(y,v,w),o.push(v,M,w)}}this.setIndex(o),this.setAttribute("position",new xt(l,3)),this.setAttribute("normal",new xt(c,3)),this.setAttribute("uv",new xt(h,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Wl(e.innerRadius,e.outerRadius,e.thetaSegments,e.phiSegments,e.thetaStart,e.thetaLength)}}class Qu extends Gt{constructor(e=1,t=32,n=16,s=0,r=Math.PI*2,a=0,o=Math.PI){super(),this.type="SphereGeometry",this.parameters={radius:e,widthSegments:t,heightSegments:n,phiStart:s,phiLength:r,thetaStart:a,thetaLength:o},t=Math.max(3,Math.floor(t)),n=Math.max(2,Math.floor(n));const l=Math.min(a+o,Math.PI);let c=0;const h=[],u=new D,d=new D,f=[],m=[],b=[],g=[];for(let p=0;p<=n;p++){const x=[],y=p/n,v=a+y*o,M=e*Math.cos(v),w=Math.sqrt(e*e-M*M);let _=0;p===0&&a===0?_=.5/t:p===n&&l===Math.PI&&(_=-.5/t);for(let S=0;S<=t;S++){const L=S/t,A=s+L*r;u.x=-w*Math.cos(A),u.y=M,u.z=w*Math.sin(A),m.push(u.x,u.y,u.z),d.copy(u).normalize(),b.push(d.x,d.y,d.z),g.push(L+_,1-y),x.push(c++)}h.push(x)}for(let p=0;p<n;p++)for(let x=0;x<t;x++){const y=h[p][x+1],v=h[p][x],M=h[p+1][x],w=h[p+1][x+1];(p!==0||a>0)&&f.push(y,v,w),(p!==n-1||l<Math.PI)&&f.push(v,M,w)}this.setIndex(f),this.setAttribute("position",new xt(m,3)),this.setAttribute("normal",new xt(b,3)),this.setAttribute("uv",new xt(g,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Qu(e.radius,e.widthSegments,e.heightSegments,e.phiStart,e.phiLength,e.thetaStart,e.thetaLength)}}class ed extends Gt{constructor(e=1,t=.4,n=12,s=48,r=Math.PI*2,a=0,o=Math.PI*2){super(),this.type="TorusGeometry",this.parameters={radius:e,tube:t,radialSegments:n,tubularSegments:s,arc:r,thetaStart:a,thetaLength:o},n=Math.floor(n),s=Math.floor(s);const l=[],c=[],h=[],u=[],d=new D,f=new D,m=new D;for(let b=0;b<=n;b++){const g=a+b/n*o;for(let p=0;p<=s;p++){const x=p/s*r;f.x=(e+t*Math.cos(g))*Math.cos(x),f.y=(e+t*Math.cos(g))*Math.sin(x),f.z=t*Math.sin(g),c.push(f.x,f.y,f.z),d.x=e*Math.cos(x),d.y=e*Math.sin(x),m.subVectors(f,d).normalize(),h.push(m.x,m.y,m.z),u.push(p/s),u.push(b/n)}}for(let b=1;b<=n;b++)for(let g=1;g<=s;g++){const p=(s+1)*b+g-1,x=(s+1)*(b-1)+g-1,y=(s+1)*(b-1)+g,v=(s+1)*b+g;l.push(p,x,v),l.push(x,y,v)}this.setIndex(l),this.setAttribute("position",new xt(c,3)),this.setAttribute("normal",new xt(h,3)),this.setAttribute("uv",new xt(u,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ed(e.radius,e.tube,e.radialSegments,e.tubularSegments,e.arc,e.thetaStart,e.thetaLength)}}function Fr(i){const e={};for(const t in i){e[t]={};for(const n in i[t]){const s=i[t][n];if(zf(s))s.isRenderTargetTexture?(Ge("UniformsUtils: Textures of render targets cannot be cloned via cloneUniforms() or mergeUniforms()."),e[t][n]=null):e[t][n]=s.clone();else if(Array.isArray(s))if(zf(s[0])){const r=[];for(let a=0,o=s.length;a<o;a++)r[a]=s[a].clone();e[t][n]=r}else e[t][n]=s.slice();else e[t][n]=s}}return e}function vn(i){const e={};for(let t=0;t<i.length;t++){const n=Fr(i[t]);for(const s in n)e[s]=n[s]}return e}function zf(i){return i&&(i.isColor||i.isMatrix3||i.isMatrix4||i.isVector2||i.isVector3||i.isVector4||i.isTexture||i.isQuaternion)}function m_(i){const e=[];for(let t=0;t<i.length;t++)e.push(i[t].clone());return e}function w0(i){const e=i.getRenderTarget();return e===null?i.outputColorSpace:e.isXRRenderTarget===!0?e.texture.colorSpace:ut.workingColorSpace}const Vi={clone:Fr,merge:vn};var g_=`void main() {
	gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
}`,b_=`void main() {
	gl_FragColor = vec4( 1.0, 0.0, 0.0, 1.0 );
}`;class kt extends Yn{constructor(e){super(),this.isShaderMaterial=!0,this.type="ShaderMaterial",this.defines={},this.uniforms={},this.uniformsGroups=[],this.vertexShader=g_,this.fragmentShader=b_,this.linewidth=1,this.wireframe=!1,this.wireframeLinewidth=1,this.fog=!1,this.lights=!1,this.clipping=!1,this.forceSinglePass=!0,this.extensions={clipCullDistance:!1,multiDraw:!1},this.defaultAttributeValues={color:[1,1,1],uv:[0,0],uv1:[0,0]},this.index0AttributeName=void 0,this.uniformsNeedUpdate=!1,this.glslVersion=null,e!==void 0&&this.setValues(e)}copy(e){return super.copy(e),this.fragmentShader=e.fragmentShader,this.vertexShader=e.vertexShader,this.uniforms=Fr(e.uniforms),this.uniformsGroups=m_(e.uniformsGroups),this.defines=Object.assign({},e.defines),this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.fog=e.fog,this.lights=e.lights,this.clipping=e.clipping,this.extensions=Object.assign({},e.extensions),this.glslVersion=e.glslVersion,this.defaultAttributeValues=Object.assign({},e.defaultAttributeValues),this.index0AttributeName=e.index0AttributeName,this.uniformsNeedUpdate=e.uniformsNeedUpdate,this}toJSON(e){const t=super.toJSON(e);t.glslVersion=this.glslVersion,t.uniforms={};for(const s in this.uniforms){const a=this.uniforms[s].value;a&&a.isTexture?t.uniforms[s]={type:"t",value:a.toJSON(e).uuid}:a&&a.isColor?t.uniforms[s]={type:"c",value:a.getHex()}:a&&a.isVector2?t.uniforms[s]={type:"v2",value:a.toArray()}:a&&a.isVector3?t.uniforms[s]={type:"v3",value:a.toArray()}:a&&a.isVector4?t.uniforms[s]={type:"v4",value:a.toArray()}:a&&a.isMatrix3?t.uniforms[s]={type:"m3",value:a.toArray()}:a&&a.isMatrix4?t.uniforms[s]={type:"m4",value:a.toArray()}:t.uniforms[s]={value:a}}Object.keys(this.defines).length>0&&(t.defines=this.defines),t.vertexShader=this.vertexShader,t.fragmentShader=this.fragmentShader,t.lights=this.lights,t.clipping=this.clipping;const n={};for(const s in this.extensions)this.extensions[s]===!0&&(n[s]=!0);return Object.keys(n).length>0&&(t.extensions=n),t}fromJSON(e,t){if(super.fromJSON(e,t),e.uniforms!==void 0)for(const n in e.uniforms){const s=e.uniforms[n];switch(this.uniforms[n]={},s.type){case"t":this.uniforms[n].value=t[s.value]||null;break;case"c":this.uniforms[n].value=new Be().setHex(s.value);break;case"v2":this.uniforms[n].value=new re().fromArray(s.value);break;case"v3":this.uniforms[n].value=new D().fromArray(s.value);break;case"v4":this.uniforms[n].value=new Lt().fromArray(s.value);break;case"m3":this.uniforms[n].value=new nt().fromArray(s.value);break;case"m4":this.uniforms[n].value=new Ye().fromArray(s.value);break;default:this.uniforms[n].value=s.value}}if(e.defines!==void 0&&(this.defines=e.defines),e.vertexShader!==void 0&&(this.vertexShader=e.vertexShader),e.fragmentShader!==void 0&&(this.fragmentShader=e.fragmentShader),e.glslVersion!==void 0&&(this.glslVersion=e.glslVersion),e.extensions!==void 0)for(const n in e.extensions)this.extensions[n]=e.extensions[n];return e.lights!==void 0&&(this.lights=e.lights),e.clipping!==void 0&&(this.clipping=e.clipping),this}}class v_ extends kt{constructor(e){super(e),this.isRawShaderMaterial=!0,this.type="RawShaderMaterial"}}class dn extends Yn{constructor(e){super(),this.isMeshStandardMaterial=!0,this.type="MeshStandardMaterial",this.defines={STANDARD:""},this.color=new Be(16777215),this.roughness=1,this.metalness=0,this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.emissive=new Be(0),this.emissiveIntensity=1,this.emissiveMap=null,this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=Sl,this.normalScale=new re(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.roughnessMap=null,this.metalnessMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new ds,this.envMapIntensity=1,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.flatShading=!1,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.defines={STANDARD:""},this.color.copy(e.color),this.roughness=e.roughness,this.metalness=e.metalness,this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.emissive.copy(e.emissive),this.emissiveMap=e.emissiveMap,this.emissiveIntensity=e.emissiveIntensity,this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.roughnessMap=e.roughnessMap,this.metalnessMap=e.metalnessMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.envMapIntensity=e.envMapIntensity,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.flatShading=e.flatShading,this.fog=e.fog,this}}class Sn extends dn{constructor(e){super(),this.isMeshPhysicalMaterial=!0,this.defines={STANDARD:"",PHYSICAL:""},this.type="MeshPhysicalMaterial",this.anisotropyRotation=0,this.anisotropyMap=null,this.clearcoatMap=null,this.clearcoatRoughness=0,this.clearcoatRoughnessMap=null,this.clearcoatNormalScale=new re(1,1),this.clearcoatNormalMap=null,this.diffuseRoughnessMap=null,this.ior=1.5,Object.defineProperty(this,"reflectivity",{get:function(){return it(2.5*(this.ior-1)/(this.ior+1),0,1)},set:function(t){this.ior=(1+.4*t)/(1-.4*t)}}),this.iridescenceMap=null,this.iridescenceIOR=1.3,this.iridescenceThicknessMinimum=100,this.iridescenceThicknessMaximum=400,this.iridescenceThicknessMap=null,this.sheenColor=new Be(0),this.sheenColorMap=null,this.sheenRoughness=1,this.sheenRoughnessMap=null,this.transmissionMap=null,this.thickness=0,this.thicknessMap=null,this.attenuationDistance=1/0,this.attenuationColor=new Be(1,1,1),this.specularIntensity=1,this.specularIntensityMap=null,this.specularColor=new Be(1,1,1),this.specularColorMap=null,this._anisotropy=0,this._clearcoat=0,this._diffuseRoughness=0,this._dispersion=0,this._iridescence=0,this._retroreflectivity=0,this._sheen=0,this._transmission=0,this.setValues(e)}get anisotropy(){return this._anisotropy}set anisotropy(e){this._anisotropy>0!=e>0&&this.version++,this._anisotropy=e}get clearcoat(){return this._clearcoat}set clearcoat(e){this._clearcoat>0!=e>0&&this.version++,this._clearcoat=e}get diffuseRoughness(){return this._diffuseRoughness}set diffuseRoughness(e){this._diffuseRoughness>0!=e>0&&this.version++,this._diffuseRoughness=e}get iridescence(){return this._iridescence}set iridescence(e){this._iridescence>0!=e>0&&this.version++,this._iridescence=e}get dispersion(){return this._dispersion}set dispersion(e){this._dispersion>0!=e>0&&this.version++,this._dispersion=e}get retroreflectivity(){return this._retroreflectivity}set retroreflectivity(e){this._retroreflectivity>0!=e>0&&this.version++,this._retroreflectivity=e}get sheen(){return this._sheen}set sheen(e){this._sheen>0!=e>0&&this.version++,this._sheen=e}get transmission(){return this._transmission}set transmission(e){this._transmission>0!=e>0&&this.version++,this._transmission=e}get iridescenceThicknessRange(){return Mr('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),[this.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum]}set iridescenceThicknessRange(e){Mr('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),this.iridescenceThicknessMinimum=e[0],this.iridescenceThicknessMaximum=e[1]}copy(e){return super.copy(e),this.defines={STANDARD:"",PHYSICAL:""},this.anisotropy=e.anisotropy,this.anisotropyRotation=e.anisotropyRotation,this.anisotropyMap=e.anisotropyMap,this.clearcoat=e.clearcoat,this.clearcoatMap=e.clearcoatMap,this.clearcoatRoughness=e.clearcoatRoughness,this.clearcoatRoughnessMap=e.clearcoatRoughnessMap,this.clearcoatNormalMap=e.clearcoatNormalMap,this.clearcoatNormalScale.copy(e.clearcoatNormalScale),this.diffuseRoughness=e.diffuseRoughness,this.diffuseRoughnessMap=e.diffuseRoughnessMap,this.dispersion=e.dispersion,this.ior=e.ior,this.iridescence=e.iridescence,this.iridescenceMap=e.iridescenceMap,this.iridescenceIOR=e.iridescenceIOR,this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum,this.iridescenceThicknessMap=e.iridescenceThicknessMap,this.retroreflectivity=e.retroreflectivity,this.sheen=e.sheen,this.sheenColor.copy(e.sheenColor),this.sheenColorMap=e.sheenColorMap,this.sheenRoughness=e.sheenRoughness,this.sheenRoughnessMap=e.sheenRoughnessMap,this.transmission=e.transmission,this.transmissionMap=e.transmissionMap,this.thickness=e.thickness,this.thicknessMap=e.thicknessMap,this.attenuationDistance=e.attenuationDistance,this.attenuationColor.copy(e.attenuationColor),this.specularIntensity=e.specularIntensity,this.specularIntensityMap=e.specularIntensityMap,this.specularColor.copy(e.specularColor),this.specularColorMap=e.specularColorMap,this}}class __ extends Yn{constructor(e){super(),this.isMeshNormalMaterial=!0,this.type="MeshNormalMaterial",this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=Sl,this.normalScale=new re(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.flatShading=!1,this.setValues(e)}copy(e){return super.copy(e),this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.flatShading=e.flatShading,this}}class x_ extends Yn{constructor(e){super(),this.isMeshDepthMaterial=!0,this.type="MeshDepthMaterial",this.depthPacking=Cb,this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.setValues(e)}copy(e){return super.copy(e),this.depthPacking=e.depthPacking,this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this}}class y_ extends Yn{constructor(e){super(),this.isMeshDistanceMaterial=!0,this.type="MeshDistanceMaterial",this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.setValues(e)}copy(e){return super.copy(e),this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this}}function as(i,e){return!i||i.constructor===e?i:typeof e.BYTES_PER_ELEMENT=="number"?new e(i):Array.prototype.slice.call(i)}function ma(i){return i!==void 0&&i.inTangents!==void 0&&i.outTangents!==void 0}function S_(i){function e(s,r){return i[s]-i[r]}const t=i.length,n=new Array(t);for(let s=0;s!==t;++s)n[s]=s;return n.sort(e),n}function Gf(i,e,t){const n=i.length,s=new i.constructor(n);for(let r=0,a=0;a!==n;++r){const o=t[r]*e;for(let l=0;l!==e;++l)s[a++]=i[o+l]}return s}function M_(i,e,t,n){let s=1,r=i[0];for(;r!==void 0&&r[n]===void 0;)r=i[s++];if(r===void 0)return;let a=r[n];if(a!==void 0)if(Array.isArray(a))do a=r[n],a!==void 0&&(e.push(r.time),t.push(...a)),r=i[s++];while(r!==void 0);else if(a.toArray!==void 0)do a=r[n],a!==void 0&&(e.push(r.time),a.toArray(t,t.length)),r=i[s++];while(r!==void 0);else do a=r[n],a!==void 0&&(e.push(r.time),t.push(a)),r=i[s++];while(r!==void 0)}class zr{constructor(e,t,n,s){this.parameterPositions=e,this._cachedIndex=0,this.resultBuffer=s!==void 0?s:new t.constructor(n),this.sampleValues=t,this.valueSize=n,this.settings=null,this.DefaultSettings_={}}evaluate(e){const t=this.parameterPositions;let n=this._cachedIndex,s=t[n],r=t[n-1];n:{e:{let a;t:{i:if(!(e<s)){for(let o=n+2;;){if(s===void 0){if(e<r)break i;return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}if(n===o)break;if(r=s,s=t[++n],e<s)break e}a=t.length;break t}if(!(e>=r)){const o=t[1];e<o&&(n=2,r=o);for(let l=n-2;;){if(r===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(n===l)break;if(s=r,r=t[--n-1],e>=r)break e}a=n,n=0;break t}break n}for(;n<a;){const o=n+a>>>1;e<t[o]?a=o:n=o+1}if(s=t[n],r=t[n-1],r===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(s===void 0)return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}this._cachedIndex=n,this.intervalChanged_(n,r,s)}return this.interpolate_(n,r,e,s)}getSettings_(){return this.settings||this.DefaultSettings_}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,r=e*s;for(let a=0;a!==s;++a)t[a]=n[r+a];return t}interpolate_(){throw new Error("THREE.Interpolant: Call to abstract method.")}intervalChanged_(){}}class w_ extends zr{constructor(e,t,n,s){super(e,t,n,s),this._weightPrev=-0,this._offsetPrev=-0,this._weightNext=-0,this._offsetNext=-0,this.DefaultSettings_={endingStart:$d,endingEnd:$d}}intervalChanged_(e,t,n){const s=this.parameterPositions;let r=e-2,a=e+1,o=s[r],l=s[a];if(o===void 0)switch(this.getSettings_().endingStart){case Yd:r=e,o=2*t-n;break;case Jd:r=s.length-2,o=t+s[r]-s[r+1];break;default:r=e,o=n}if(l===void 0)switch(this.getSettings_().endingEnd){case Yd:a=e,l=2*n-t;break;case Jd:a=1,l=n+s[1]-s[0];break;default:a=e-1,l=t}const c=(n-t)*.5,h=this.valueSize;this._weightPrev=c/(t-o),this._weightNext=c/(l-n),this._offsetPrev=r*h,this._offsetNext=a*h}interpolate_(e,t,n,s){const r=this.resultBuffer,a=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this._offsetPrev,u=this._offsetNext,d=this._weightPrev,f=this._weightNext,m=(n-t)/(s-t),b=m*m,g=b*m,p=-d*g+2*d*b-d*m,x=(1+d)*g+(-1.5-2*d)*b+(-.5+d)*m+1,y=(-1-f)*g+(1.5+f)*b+.5*m,v=f*g-f*b;for(let M=0;M!==o;++M)r[M]=p*a[h+M]+x*a[c+M]+y*a[l+M]+v*a[u+M];return r}}class T_ extends zr{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const r=this.resultBuffer,a=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=(n-t)/(s-t),u=1-h;for(let d=0;d!==o;++d)r[d]=a[c+d]*u+a[l+d]*h;return r}}class E_ extends zr{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e){return this.copySampleValue_(e-1)}}class A_ extends zr{interpolate_(e,t,n,s){const r=this.resultBuffer,a=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this.inTangents,u=this.outTangents;if(!h||!u){const m=(n-t)/(s-t),b=1-m;for(let g=0;g!==o;++g)r[g]=a[c+g]*b+a[l+g]*m;return r}const d=o*2,f=e-1;for(let m=0;m!==o;++m){const b=a[c+m],g=a[l+m],p=f*d+m*2,x=u[p],y=u[p+1],v=e*d+m*2,M=h[v],w=h[v+1],_=C_(n,t,x,M,s);r[m]=T0(_,b,y,w,g)}return r}}function T0(i,e,t,n,s){const r=1-i;return r*r*r*e+3*r*r*i*t+3*r*i*i*n+i*i*i*s}function R_(i,e,t,n,s){const r=1-i;return 3*r*r*(t-e)+6*r*i*(n-t)+3*i*i*(s-n)}function C_(i,e,t,n,s){let r=(i-e)/(s-e);for(let a=0;a<8;a++){const o=T0(r,e,t,n,s)-i;if(Math.abs(o)<1e-10)break;const l=R_(r,e,t,n,s);if(Math.abs(l)<1e-10)break;r=Math.max(0,Math.min(1,r-o/l))}return r}class hi{constructor(e,t,n,s){if(e===void 0)throw new Error("THREE.KeyframeTrack: track name is undefined");if(t===void 0||t.length===0)throw new Error("THREE.KeyframeTrack: no keyframes in track named "+e);this.name=e,this.times=as(t,this.TimeBufferType),this.values=as(n,this.ValueBufferType),this.setInterpolation(s||this.DefaultInterpolation)}static toJSON(e){const t=e.constructor;let n;if(t.toJSON!==this.toJSON)n=t.toJSON(e);else{n={name:e.name,times:as(e.times,Array),values:as(e.values,Array)};const s=e.getInterpolation();s!==e.DefaultInterpolation&&(n.interpolation=s),ma(e.settings)&&(n.settings={inTangents:as(e.settings.inTangents,Array),outTangents:as(e.settings.outTangents,Array)})}return n.type=e.ValueTypeName,n}InterpolantFactoryMethodDiscrete(e){return new E_(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodLinear(e){return new T_(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodSmooth(e){return new w_(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodBezier(e){const t=new A_(this.times,this.values,this.getValueSize(),e);return this.settings&&(t.inTangents=this.settings.inTangents,t.outTangents=this.settings.outTangents),t}setInterpolation(e){let t;switch(e){case za:t=this.InterpolantFactoryMethodDiscrete;break;case Ga:t=this.InterpolantFactoryMethodLinear;break;case cc:t=this.InterpolantFactoryMethodSmooth;break;case Kd:t=this.InterpolantFactoryMethodBezier;break}if(t===void 0){const n="unsupported interpolation for "+this.ValueTypeName+" keyframe track named "+this.name;if(this.createInterpolant===void 0)if(e!==this.DefaultInterpolation)this.setInterpolation(this.DefaultInterpolation);else throw new Error(n);return Ge("KeyframeTrack:",n),this}return this.createInterpolant=t,this}getInterpolation(){switch(this.createInterpolant){case this.InterpolantFactoryMethodDiscrete:return za;case this.InterpolantFactoryMethodLinear:return Ga;case this.InterpolantFactoryMethodSmooth:return cc;case this.InterpolantFactoryMethodBezier:return Kd}}getValueSize(){return this.values.length/this.times.length}shift(e){if(e!==0){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]+=e;ma(this.settings)&&(Hf(this.settings.inTangents,e),Hf(this.settings.outTangents,e))}return this}scale(e){if(e!==1){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]*=e;ma(this.settings)&&(Vf(this.settings.inTangents,e),Vf(this.settings.outTangents,e))}return this}trim(e,t){const n=this.times,s=n.length;let r=0,a=s-1;for(;r!==s&&n[r]<e;)++r;for(;a!==-1&&n[a]>t;)--a;if(++a,r!==0||a!==s){r>=a&&(a=Math.max(a,1),r=a-1);const o=this.getValueSize();this.times=n.slice(r,a),this.values=this.values.slice(r*o,a*o)}return this}validate(){let e=!0;const t=this.getValueSize();t-Math.floor(t)!==0&&(Ke("KeyframeTrack: Invalid value size in track.",this),e=!1);const n=this.times,s=this.values,r=n.length;r===0&&(Ke("KeyframeTrack: Track is empty.",this),e=!1);let a=null;for(let o=0;o!==r;o++){const l=n[o];if(typeof l=="number"&&isNaN(l)){Ke("KeyframeTrack: Time is not a valid number.",this,o,l),e=!1;break}if(a!==null&&a>l){Ke("KeyframeTrack: Out of order keys.",this,o,l,a),e=!1;break}a=l}if(s!==void 0&&kb(s))for(let o=0,l=s.length;o!==l;++o){const c=s[o];if(isNaN(c)){Ke("KeyframeTrack: Value is not a valid number.",this,o,c),e=!1;break}}return e}optimize(){const e=this.times.slice(),t=this.values.slice(),n=this.getValueSize(),s=this.getInterpolation()===cc,r=e.length-1;let a=1;for(let o=1;o<r;++o){let l=!1;const c=e[o],h=e[o+1];if(c!==h&&(o!==1||c!==e[0]))if(s)l=!0;else{const u=o*n,d=u-n,f=u+n;for(let m=0;m!==n;++m){const b=t[u+m];if(b!==t[d+m]||b!==t[f+m]){l=!0;break}}}if(l){if(o!==a){e[a]=e[o];const u=o*n,d=a*n;for(let f=0;f!==n;++f)t[d+f]=t[u+f]}++a}}if(r>0){e[a]=e[r];for(let o=r*n,l=a*n,c=0;c!==n;++c)t[l+c]=t[o+c];++a}return a!==e.length?(this.times=e.slice(0,a),this.values=t.slice(0,a*n)):(this.times=e,this.values=t),this}clone(){const e=this.times.slice(),t=this.values.slice(),n=this.constructor,s=new n(this.name,e,t);return s.createInterpolant=this.createInterpolant,ma(this.settings)&&(s.settings={inTangents:this.settings.inTangents.slice(),outTangents:this.settings.outTangents.slice()}),s}}function Hf(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]+=e}function Vf(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]*=e}hi.prototype.ValueTypeName="";hi.prototype.TimeBufferType=Float32Array;hi.prototype.ValueBufferType=Float32Array;hi.prototype.DefaultInterpolation=Ga;class Gr extends hi{constructor(e,t,n){super(e,t,n)}}Gr.prototype.ValueTypeName="bool";Gr.prototype.ValueBufferType=Array;Gr.prototype.DefaultInterpolation=za;Gr.prototype.InterpolantFactoryMethodLinear=void 0;Gr.prototype.InterpolantFactoryMethodSmooth=void 0;class E0 extends hi{constructor(e,t,n,s){super(e,t,n,s)}}E0.prototype.ValueTypeName="color";class Ja extends hi{constructor(e,t,n,s){super(e,t,n,s)}}Ja.prototype.ValueTypeName="number";class P_ extends zr{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const r=this.resultBuffer,a=this.sampleValues,o=this.valueSize,l=(n-t)/(s-t);let c=e*o;for(let h=c+o;c!==h;c+=4)Qn.slerpFlat(r,0,a,c-o,a,c,l);return r}}class Za extends hi{constructor(e,t,n,s){super(e,t,n,s)}InterpolantFactoryMethodLinear(e){return new P_(this.times,this.values,this.getValueSize(),e)}}Za.prototype.ValueTypeName="quaternion";Za.prototype.InterpolantFactoryMethodSmooth=void 0;class Hr extends hi{constructor(e,t,n){super(e,t,n)}}Hr.prototype.ValueTypeName="string";Hr.prototype.ValueBufferType=Array;Hr.prototype.DefaultInterpolation=za;Hr.prototype.InterpolantFactoryMethodLinear=void 0;Hr.prototype.InterpolantFactoryMethodSmooth=void 0;class Rl extends hi{constructor(e,t,n,s){super(e,t,n,s)}}Rl.prototype.ValueTypeName="vector";class L_{constructor(e="",t=-1,n=[],s=Ab){this.name=e,this.tracks=n,this.duration=t,this.blendMode=s,this.uuid=ci(),this.userData={},this.duration<0&&this.resetDuration()}static parse(e){const t=[],n=e.tracks,s=1/(e.fps||1);for(let a=0,o=n.length;a!==o;++a)t.push(N_(n[a]).scale(s));const r=new this(e.name,e.duration,t,e.blendMode);return r.uuid=e.uuid,r.userData=JSON.parse(e.userData||"{}"),r}static toJSON(e){const t=[],n=e.tracks,s={name:e.name,duration:e.duration,tracks:t,uuid:e.uuid,blendMode:e.blendMode,userData:JSON.stringify(e.userData)};for(let r=0,a=n.length;r!==a;++r)t.push(hi.toJSON(n[r]));return s}static CreateFromMorphTargetSequence(e,t,n,s){const r=t.length,a=[];for(let o=0;o<r;o++){let l=[],c=[];l.push((o+r-1)%r,o,(o+1)%r),c.push(0,1,0);const h=S_(l);l=Gf(l,1,h),c=Gf(c,1,h),!s&&l[0]===0&&(l.push(r),c.push(c[0])),a.push(new Ja(".morphTargetInfluences["+t[o].name+"]",l,c).scale(1/n))}return new this(e,-1,a)}static findByName(e,t){let n=e;if(!Array.isArray(e)){const s=e;n=s.geometry&&s.geometry.animations||s.animations}for(let s=0;s<n.length;s++)if(n[s].name===t)return n[s];return null}static CreateClipsFromMorphTargetSequences(e,t,n){const s={},r=/^([\w-]*?)([\d]+)$/;for(let o=0,l=e.length;o<l;o++){const c=e[o],h=c.name.match(r);if(h&&h.length>1){const u=h[1];let d=s[u];d||(s[u]=d=[]),d.push(c)}}const a=[];for(const o in s)a.push(this.CreateFromMorphTargetSequence(o,s[o],t,n));return a}resetDuration(){const e=this.tracks;let t=0;for(let n=0,s=e.length;n!==s;++n){const r=this.tracks[n];t=Math.max(t,r.times[r.times.length-1])}return this.duration=t,this}trim(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].trim(0,this.duration);return this}validate(){let e=!0;for(let t=0;t<this.tracks.length;t++)e=e&&this.tracks[t].validate();return e}optimize(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].optimize();return this}clone(){const e=[];for(let n=0;n<this.tracks.length;n++)e.push(this.tracks[n].clone());const t=new this.constructor(this.name,this.duration,e,this.blendMode);return t.userData=JSON.parse(JSON.stringify(this.userData)),t}toJSON(){return this.constructor.toJSON(this)}}function D_(i){switch(i.toLowerCase()){case"scalar":case"double":case"float":case"number":case"integer":return Ja;case"vector":case"vector2":case"vector3":case"vector4":return Rl;case"color":return E0;case"quaternion":return Za;case"bool":case"boolean":return Gr;case"string":return Hr}throw new Error("THREE.KeyframeTrack: Unsupported typeName: "+i)}function N_(i){if(i.type===void 0)throw new Error("THREE.KeyframeTrack: track type undefined, can not parse");const e=D_(i.type);if(i.times===void 0){const n=[],s=[];M_(i.keys,n,s,"value"),i.times=n,i.values=s}let t;return e.parse!==void 0?t=e.parse(i):t=new e(i.name,i.times,i.values,i.interpolation),ma(i.settings)&&(t.settings={inTangents:as(i.settings.inTangents,Float32Array),outTangents:as(i.settings.outTangents,Float32Array)}),t}const qi={enabled:!1,files:{},add:function(i,e){this.enabled!==!1&&(Wf(i)||(this.files[i]=e))},get:function(i){if(this.enabled!==!1&&!Wf(i))return this.files[i]},remove:function(i){delete this.files[i]},clear:function(){this.files={}}};function Wf(i){try{const e=i.slice(i.indexOf(":")+1);return new URL(e).protocol==="blob:"}catch{return!1}}class I_{constructor(e,t,n){const s=this;let r=!1,a=0,o=0,l;const c=[];this.onStart=void 0,this.onLoad=e,this.onProgress=t,this.onError=n,this._abortController=null,this.itemStart=function(h){o++,r===!1&&s.onStart!==void 0&&s.onStart(h,a,o),r=!0},this.itemEnd=function(h){a++,s.onProgress!==void 0&&s.onProgress(h,a,o),a===o&&(r=!1,s.onLoad!==void 0&&s.onLoad())},this.itemError=function(h){s.onError!==void 0&&s.onError(h)},this.resolveURL=function(h){return h=h.normalize("NFC"),l?l(h):h},this.setURLModifier=function(h){return l=h,this},this.addHandler=function(h,u){return c.push(h,u),this},this.removeHandler=function(h){const u=c.indexOf(h);return u!==-1&&c.splice(u,2),this},this.getHandler=function(h){for(let u=0,d=c.length;u<d;u+=2){const f=c[u],m=c[u+1];if(f.global&&(f.lastIndex=0),f.test(h))return m}return null},this.abort=function(){return this.abortController.abort(),this._abortController=null,this}}get abortController(){return this._abortController||(this._abortController=new AbortController),this._abortController}}const F_=new I_;class Hs{constructor(e){this.manager=e!==void 0?e:F_,this.crossOrigin="anonymous",this.withCredentials=!1,this.path="",this.resourcePath="",this.requestHeader={},this.priority="auto",this.cache="default",typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}load(){}loadAsync(e,t){const n=this;return new Promise(function(s,r){n.load(e,s,t,r)})}parse(){}setCrossOrigin(e){return this.crossOrigin=e,this}setWithCredentials(e){return this.withCredentials=e,this}setPath(e){return this.path=e,this}setResourcePath(e){return this.resourcePath=e,this}setRequestHeader(e){return this.requestHeader=e,this}setPriority(e){return this.priority=e,this}setCache(e){return this.cache=e,this}abort(){return this}}Hs.DEFAULT_MATERIAL_NAME="__DEFAULT";const Ii={};class U_ extends Error{constructor(e,t){super(e),this.response=t}}class td extends Hs{constructor(e){super(e),this.mimeType="",this.responseType="",this._abortController=new AbortController}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const r=qi.get(`file:${e}`);if(r!==void 0){this.manager.itemStart(e),setTimeout(()=>{t&&t(r),this.manager.itemEnd(e)},0);return}if(Ii[e]!==void 0){Ii[e].push({onLoad:t,onProgress:n,onError:s});return}Ii[e]=[],Ii[e].push({onLoad:t,onProgress:n,onError:s});const a=new Request(e,{headers:new Headers(this.requestHeader),credentials:this.withCredentials?"include":"same-origin",priority:this.priority,cache:this.cache,signal:typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal}),o=this.mimeType,l=this.responseType;fetch(a).then(c=>{if(c.status===200||c.status===0){if(c.status===0&&Ge("FileLoader: HTTP Status 0 received."),typeof ReadableStream>"u"||c.body===void 0||c.body.getReader===void 0)return c;const h=Ii[e],u=c.body.getReader(),d=c.headers.get("X-File-Size")||c.headers.get("Content-Length"),f=d?parseInt(d):0,m=f!==0;let b=0;const g=new ReadableStream({start(p){x();function x(){u.read().then(({done:y,value:v})=>{if(y)p.close();else{b+=v.byteLength;const M=new ProgressEvent("progress",{lengthComputable:m,loaded:b,total:f});for(let w=0,_=h.length;w<_;w++){const S=h[w];S.onProgress&&S.onProgress(M)}p.enqueue(v),x()}},y=>{p.error(y)})}}});return new Response(g)}else throw new U_(`fetch for "${c.url}" responded with ${c.status}: ${c.statusText}`,c)}).then(c=>{switch(l){case"arraybuffer":return c.arrayBuffer();case"blob":return c.blob();case"document":return c.text().then(h=>new DOMParser().parseFromString(h,o));case"json":return c.json();default:if(o==="")return c.text();{const u=/charset="?([^;"\s]*)"?/i.exec(o),d=u&&u[1]?u[1].toLowerCase():void 0,f=new TextDecoder(d);return c.arrayBuffer().then(m=>f.decode(m))}}}).then(c=>{qi.add(`file:${e}`,c);const h=Ii[e];delete Ii[e];for(let u=0,d=h.length;u<d;u++){const f=h[u];f.onLoad&&f.onLoad(c)}}).catch(c=>{const h=Ii[e];if(h===void 0)throw this.manager.itemError(e),c;delete Ii[e];for(let u=0,d=h.length;u<d;u++){const f=h[u];f.onError&&f.onError(c)}this.manager.itemError(e)}).finally(()=>{this.manager.itemEnd(e)}),this.manager.itemStart(e)}setResponseType(e){return this.responseType=e,this}setMimeType(e){return this.mimeType=e,this}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const rr=new WeakMap;class O_ extends Hs{constructor(e){super(e)}load(e,t,n,s){this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const r=this,a=qi.get(`image:${e}`);if(a!==void 0){if(a.complete===!0)r.manager.itemStart(e),setTimeout(function(){t&&t(a),r.manager.itemEnd(e)},0);else{let u=rr.get(a);u===void 0&&(u=[],rr.set(a,u)),u.push({onLoad:t,onError:s})}return a}const o=Va("img");function l(){h(),t&&t(this);const u=rr.get(this)||[];for(let d=0;d<u.length;d++){const f=u[d];f.onLoad&&f.onLoad(this)}rr.delete(this),r.manager.itemEnd(e)}function c(u){h(),s&&s(u),qi.remove(`image:${e}`);const d=rr.get(this)||[];for(let f=0;f<d.length;f++){const m=d[f];m.onError&&m.onError(u)}rr.delete(this),r.manager.itemError(e),r.manager.itemEnd(e)}function h(){o.removeEventListener("load",l,!1),o.removeEventListener("error",c,!1)}return o.addEventListener("load",l,!1),o.addEventListener("error",c,!1),e.slice(0,5)!=="data:"&&this.crossOrigin!==void 0&&(o.crossOrigin=this.crossOrigin),qi.add(`image:${e}`,o),r.manager.itemStart(e),o.fetchPriority=this.priority,o.src=e,o}}class k_ extends Hs{constructor(e){super(e)}load(e,t,n,s){const r=this,a=new Bs,o=new td(this.manager);return o.setPriority(this.priority),o.setCache(this.cache),o.setResponseType("arraybuffer"),o.setRequestHeader(this.requestHeader),o.setPath(this.path),o.setWithCredentials(r.withCredentials),o.load(e,function(l){let c;try{c=r.parse(l)}catch(h){s!==void 0?s(h):Ke(h);return}r._applyTexData(a,c),t&&t(a,c)},n,s),a}createDataTexture(e){const t=new Bs;return this._applyTexData(t,this.parse(e)),t}_applyTexData(e,t){t.image!==void 0?e.image=t.image:t.data!==void 0&&(e.image.width=t.width,e.image.height=t.height,e.image.data=t.data),e.wrapS=t.wrapS!==void 0?t.wrapS:On,e.wrapT=t.wrapT!==void 0?t.wrapT:On,e.magFilter=t.magFilter!==void 0?t.magFilter:Bt,e.minFilter=t.minFilter!==void 0?t.minFilter:Bt,e.anisotropy=t.anisotropy!==void 0?t.anisotropy:1,t.colorSpace!==void 0&&(e.colorSpace=t.colorSpace),t.flipY!==void 0&&(e.flipY=t.flipY),t.format!==void 0&&(e.format=t.format),t.type!==void 0&&(e.type=t.type),t.mipmaps!==void 0&&(e.mipmaps=t.mipmaps,e.minFilter=ri),t.mipmapCount===1&&(e.minFilter=Bt),t.generateMipmaps!==void 0&&(e.generateMipmaps=t.generateMipmaps),e.needsUpdate=!0}}class B_ extends Hs{constructor(e){super(e)}load(e,t,n,s){const r=new Wt,a=new O_(this.manager);return a.setPriority(this.priority),a.setCache(this.cache),a.setCrossOrigin(this.crossOrigin),a.setPath(this.path),a.load(e,function(o){r.image=o,r.needsUpdate=!0,t!==void 0&&t(r)},n,s),r}}class ql extends Ct{static registerNode(e){this.prototype._lightNode=e}constructor(e,t=1){super(),this.isLight=!0,this.type="Light",this.color=new Be(e),this.intensity=t}copy(e,t){return super.copy(e,t),this.color.copy(e.color),this.intensity=e.intensity,this}toJSON(e){const t=super.toJSON(e);return t.object.color=this.color.getHex(),t.object.intensity=this.intensity,t}}class A0 extends ql{constructor(e,t,n){super(e,n),this.isHemisphereLight=!0,this.type="HemisphereLight",this.position.copy(Ct.DEFAULT_UP),this.updateMatrix(),this.groundColor=new Be(t)}copy(e,t){return super.copy(e,t),this.groundColor.copy(e.groundColor),this}toJSON(e){const t=super.toJSON(e);return t.object.groundColor=this.groundColor.getHex(),t}}const kc=new Ye,qf=new D,Xf=new D;class nd{constructor(e){this.camera=e,this.intensity=1,this.bias=0,this.biasNode=null,this.normalBias=0,this.radius=1,this.blurSamples=8,this.mapSize=new re(512,512),this.mapType=En,this.map=null,this.mapPass=null,this.matrix=new Ye,this.autoUpdate=!0,this.needsUpdate=!1,this._frustum=new Xa,this._frameExtents=new re(1,1),this._viewportCount=1,this._viewports=[new Lt(0,0,1,1)]}getViewportCount(){return this._viewportCount}getCamera(){return this.camera}getFrustum(){return this._frustum}updateMatrices(e){const t=this.camera;qf.setFromMatrixPosition(e.matrixWorld),t.position.copy(qf),Xf.setFromMatrixPosition(e.target.matrixWorld),t.lookAt(Xf),t.updateMatrixWorld(),this._updateMatrix(t,this.matrix,this._frustum)}_updateMatrix(e,t,n,s){kc.multiplyMatrices(e.projectionMatrix,e.matrixWorldInverse),n.setFromProjectionMatrix(kc,e.coordinateSystem,e.reversedDepth);const r=this._frameExtents,a=s?s.z/r.x:1,o=s?s.w/r.y:1,l=s?s.x/r.x:0,c=s?s.y/r.y:0;e.coordinateSystem===Ha||e.reversedDepth?t.set(.5*a,0,0,.5*a+l,0,.5*o,0,.5*o+c,0,0,1,0,0,0,0,1):t.set(.5*a,0,0,.5*a+l,0,.5*o,0,.5*o+c,0,0,.5,.5,0,0,0,1),t.multiply(kc)}getViewport(e){return this._viewports[e]}getFrameExtents(){return this._frameExtents}dispose(){this.map&&this.map.dispose(),this.mapPass&&this.mapPass.dispose()}copy(e){return this.camera=e.camera.clone(),this.intensity=e.intensity,this.bias=e.bias,this.radius=e.radius,this.autoUpdate=e.autoUpdate,this.needsUpdate=e.needsUpdate,this.normalBias=e.normalBias,this.blurSamples=e.blurSamples,this.mapSize.copy(e.mapSize),this.mapType=e.mapType,this.biasNode=e.biasNode,this}clone(){return new this.constructor().copy(this)}toJSON(){const e={};return e.intensity=this.intensity,e.bias=this.bias,e.normalBias=this.normalBias,e.radius=this.radius,e.blurSamples=this.blurSamples,e.mapSize=this.mapSize.toArray(),e.mapType=this.mapType,e.camera=this.camera.toJSON(!1).object,delete e.camera.matrix,e}}const ko=new D,Bo=new Qn,ui=new D;class R0 extends Ct{constructor(){super(),this.isCamera=!0,this.type="Camera",this.matrixWorldInverse=new Ye,this.projectionMatrix=new Ye,this.projectionMatrixInverse=new Ye,this.coordinateSystem=ai,this._reversedDepth=!1}get reversedDepth(){return this._reversedDepth}copy(e,t){return super.copy(e,t),this.matrixWorldInverse.copy(e.matrixWorldInverse),this.projectionMatrix.copy(e.projectionMatrix),this.projectionMatrixInverse.copy(e.projectionMatrixInverse),this.coordinateSystem=e.coordinateSystem,this}getWorldDirection(e){return super.getWorldDirection(e).negate()}updateMatrixWorld(e){super.updateMatrixWorld(e),this.matrixWorld.decompose(ko,Bo,ui),ui.x===1&&ui.y===1&&ui.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(ko,Bo,ui.set(1,1,1)).invert()}updateWorldMatrix(e,t,n=!1){super.updateWorldMatrix(e,t,n),this.matrixWorld.decompose(ko,Bo,ui),ui.x===1&&ui.y===1&&ui.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(ko,Bo,ui.set(1,1,1)).invert()}clone(){return new this.constructor().copy(this)}}const ns=new D,jf=new re,Kf=new re;class Tn extends R0{constructor(e=50,t=1,n=.1,s=2e3){super(),this.isPerspectiveCamera=!0,this.type="PerspectiveCamera",this.fov=e,this.zoom=1,this.near=n,this.far=s,this.focus=10,this.aspect=t,this.view=null,this.filmGauge=35,this.filmOffset=0,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.fov=e.fov,this.zoom=e.zoom,this.near=e.near,this.far=e.far,this.focus=e.focus,this.aspect=e.aspect,this.view=e.view===null?null:Object.assign({},e.view),this.filmGauge=e.filmGauge,this.filmOffset=e.filmOffset,this}setFocalLength(e){const t=.5*this.getFilmHeight()/e;this.fov=Nr*2*Math.atan(t),this.updateProjectionMatrix()}getFocalLength(){const e=Math.tan(Ea*.5*this.fov);return .5*this.getFilmHeight()/e}getEffectiveFOV(){return Nr*2*Math.atan(Math.tan(Ea*.5*this.fov)/this.zoom)}getFilmWidth(){return this.filmGauge*Math.min(this.aspect,1)}getFilmHeight(){return this.filmGauge/Math.max(this.aspect,1)}getViewBounds(e,t,n){ns.set(-1,-1,.5).applyMatrix4(this.projectionMatrixInverse),t.set(ns.x,ns.y).multiplyScalar(-e/ns.z),ns.set(1,1,.5).applyMatrix4(this.projectionMatrixInverse),n.set(ns.x,ns.y).multiplyScalar(-e/ns.z)}getViewSize(e,t){return this.getViewBounds(e,jf,Kf),t.subVectors(Kf,jf)}setViewOffset(e,t,n,s,r,a){this.aspect=e/t,this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=r,this.view.height=a,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=this.near;let t=e*Math.tan(Ea*.5*this.fov)/this.zoom,n=2*t,s=this.aspect*n,r=-.5*s;const a=this.view;if(this.view!==null&&this.view.enabled){const l=a.fullWidth,c=a.fullHeight;r+=a.offsetX*s/l,t-=a.offsetY*n/c,s*=a.width/l,n*=a.height/c}const o=this.filmOffset;o!==0&&(r+=e*o/this.getFilmWidth()),this.projectionMatrix.makePerspective(r,r+s,t,t-n,e,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.fov=this.fov,t.object.zoom=this.zoom,t.object.near=this.near,t.object.far=this.far,t.object.focus=this.focus,t.object.aspect=this.aspect,this.view!==null&&(t.object.view=Object.assign({},this.view)),t.object.filmGauge=this.filmGauge,t.object.filmOffset=this.filmOffset,t}}class z_ extends nd{constructor(){super(new Tn(50,1,.5,500)),this.isSpotLightShadow=!0,this.focus=1,this.aspect=1}updateMatrices(e){const t=this.camera,n=Nr*2*e.angle*this.focus,s=this.mapSize.width/this.mapSize.height*this.aspect,r=e.distance||t.far;(n!==t.fov||s!==t.aspect||r!==t.far)&&(t.fov=n,t.aspect=s,t.far=r,t.updateProjectionMatrix()),super.updateMatrices(e)}copy(e){return super.copy(e),this.focus=e.focus,this.aspect=e.aspect,this}toJSON(){const e=super.toJSON();return e.focus=this.focus,e.aspect=this.aspect,e}}class id extends ql{constructor(e,t,n=0,s=Math.PI/3,r=0,a=2){super(e,t),this.isSpotLight=!0,this.type="SpotLight",this.position.copy(Ct.DEFAULT_UP),this.updateMatrix(),this.target=new Ct,this.distance=n,this.angle=s,this.penumbra=r,this.decay=a,this.map=null,this.shadow=new z_}get power(){return this.intensity*Math.PI}set power(e){this.intensity=e/Math.PI}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.angle=e.angle,this.penumbra=e.penumbra,this.decay=e.decay,this.target=e.target.clone(),this.map=e.map,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.angle=this.angle,t.object.decay=this.decay,t.object.penumbra=this.penumbra,t.object.target=this.target.uuid,this.map&&this.map.isTexture&&(t.object.map=this.map.toJSON(e).uuid),t.object.shadow=this.shadow.toJSON(),t}}class G_ extends nd{constructor(){super(new Tn(90,1,.5,500)),this.isPointLightShadow=!0}}class C0 extends ql{constructor(e,t,n=0,s=2){super(e,t),this.isPointLight=!0,this.type="PointLight",this.distance=n,this.decay=s,this.shadow=new G_}get power(){return this.intensity*4*Math.PI}set power(e){this.intensity=e/(4*Math.PI)}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.decay=e.decay,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.decay=this.decay,t.object.shadow=this.shadow.toJSON(),t}}class Xl extends R0{constructor(e=-1,t=1,n=1,s=-1,r=.1,a=2e3){super(),this.isOrthographicCamera=!0,this.type="OrthographicCamera",this.zoom=1,this.view=null,this.left=e,this.right=t,this.top=n,this.bottom=s,this.near=r,this.far=a,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.left=e.left,this.right=e.right,this.top=e.top,this.bottom=e.bottom,this.near=e.near,this.far=e.far,this.zoom=e.zoom,this.view=e.view===null?null:Object.assign({},e.view),this}setViewOffset(e,t,n,s,r,a){this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=r,this.view.height=a,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=(this.right-this.left)/(2*this.zoom),t=(this.top-this.bottom)/(2*this.zoom),n=(this.right+this.left)/2,s=(this.top+this.bottom)/2;let r=n-e,a=n+e,o=s+t,l=s-t;if(this.view!==null&&this.view.enabled){const c=(this.right-this.left)/this.view.fullWidth/this.zoom,h=(this.top-this.bottom)/this.view.fullHeight/this.zoom;r+=c*this.view.offsetX,a=r+c*this.view.width,o-=h*this.view.offsetY,l=o-h*this.view.height}this.projectionMatrix.makeOrthographic(r,a,o,l,this.near,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.zoom=this.zoom,t.object.left=this.left,t.object.right=this.right,t.object.top=this.top,t.object.bottom=this.bottom,t.object.near=this.near,t.object.far=this.far,this.view!==null&&(t.object.view=Object.assign({},this.view)),t}}class H_ extends nd{constructor(){super(new Xl(-5,5,5,-5,.5,500)),this.isDirectionalLightShadow=!0}}class au extends ql{constructor(e,t){super(e,t),this.isDirectionalLight=!0,this.type="DirectionalLight",this.position.copy(Ct.DEFAULT_UP),this.updateMatrix(),this.target=new Ct,this.shadow=new H_}dispose(){super.dispose(),this.shadow.dispose()}copy(e){return super.copy(e),this.target=e.target.clone(),this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.shadow=this.shadow.toJSON(),t.object.target=this.target.uuid,t}}class Pa{static extractUrlBase(e){const t=e.lastIndexOf("/");return t===-1?"./":e.slice(0,t+1)}static resolveURL(e,t){return typeof e!="string"||e===""?"":(/^https?:\/\//i.test(t)&&/^\//.test(e)&&(t=t.replace(/(^https?:\/\/[^\/]+).*/i,"$1")),/^(https?:)?\/\//i.test(e)||/^data:.*,.*$/i.test(e)||/^blob:.*$/i.test(e)?e:t+e)}}const Bc=new WeakMap;class V_ extends Hs{constructor(e){super(e),this.isImageBitmapLoader=!0,typeof createImageBitmap>"u"&&Ge("ImageBitmapLoader: createImageBitmap() not supported."),typeof fetch>"u"&&Ge("ImageBitmapLoader: fetch() not supported."),this.options={premultiplyAlpha:"none"},this._abortController=new AbortController}setOptions(e){return this.options=e,this}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const r=this,a=qi.get(`image-bitmap:${e}`);if(a!==void 0){if(r.manager.itemStart(e),a.then){a.then(c=>{Bc.has(a)===!0?(s&&s(Bc.get(a)),r.manager.itemError(e),r.manager.itemEnd(e)):(t&&t(c),r.manager.itemEnd(e))});return}setTimeout(function(){t&&t(a),r.manager.itemEnd(e)},0);return}const o={};o.credentials=this.withCredentials||this.crossOrigin!=="anonymous"?"include":"same-origin",o.headers=this.requestHeader,o.priority=this.priority,o.cache=this.cache,o.signal=typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal;const l=fetch(e,o).then(function(c){return c.blob()}).then(function(c){return createImageBitmap(c,Object.assign({},r.options,{colorSpaceConversion:"none"}))}).then(function(c){return qi.add(`image-bitmap:${e}`,c),t&&t(c),r.manager.itemEnd(e),c}).catch(function(c){s&&s(c),Bc.set(l,c),qi.remove(`image-bitmap:${e}`),r.manager.itemError(e),r.manager.itemEnd(e)});qi.add(`image-bitmap:${e}`,l),r.manager.itemStart(e)}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const ar=-90,or=1;class ou extends Ct{constructor(e,t,n){super(),this.type="CubeCamera",this.renderTarget=n,this.coordinateSystem=null,this.activeMipmapLevel=0;const s=new Tn(ar,or,e,t);s.layers=this.layers,this.add(s);const r=new Tn(ar,or,e,t);r.layers=this.layers,this.add(r);const a=new Tn(ar,or,e,t);a.layers=this.layers,this.add(a);const o=new Tn(ar,or,e,t);o.layers=this.layers,this.add(o);const l=new Tn(ar,or,e,t);l.layers=this.layers,this.add(l);const c=new Tn(ar,or,e,t);c.layers=this.layers,this.add(c)}updateCoordinateSystem(){const e=this.coordinateSystem,t=this.children.concat(),[n,s,r,a,o,l]=t;for(const c of t)this.remove(c);if(e===ai)n.up.set(0,1,0),n.lookAt(1,0,0),s.up.set(0,1,0),s.lookAt(-1,0,0),r.up.set(0,0,-1),r.lookAt(0,1,0),a.up.set(0,0,1),a.lookAt(0,-1,0),o.up.set(0,1,0),o.lookAt(0,0,1),l.up.set(0,1,0),l.lookAt(0,0,-1);else if(e===Ha)n.up.set(0,-1,0),n.lookAt(-1,0,0),s.up.set(0,-1,0),s.lookAt(1,0,0),r.up.set(0,0,1),r.lookAt(0,1,0),a.up.set(0,0,-1),a.lookAt(0,-1,0),o.up.set(0,-1,0),o.lookAt(0,0,1),l.up.set(0,-1,0),l.lookAt(0,0,-1);else throw new Error("THREE.CubeCamera.updateCoordinateSystem(): Invalid coordinate system: "+e);for(const c of t)this.add(c),c.updateMatrixWorld()}update(e,t){this.parent===null&&this.updateMatrixWorld();const{renderTarget:n,activeMipmapLevel:s}=this;this.coordinateSystem!==e.coordinateSystem&&(this.coordinateSystem=e.coordinateSystem,this.updateCoordinateSystem());const[r,a,o,l,c,h]=this.children,u=e.getRenderTarget(),d=e.getActiveCubeFace(),f=e.getActiveMipmapLevel(),m=e.xr.enabled;e.xr.enabled=!1;const b=n.texture.mipmapsAutoUpdate;n.texture.mipmapsAutoUpdate=!1;let g=!1;e.isWebGLRenderer===!0?g=e.state.buffers.depth.getReversed():g=e.reversedDepthBuffer,e.setRenderTarget(n,0,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,r),e.setRenderTarget(n,1,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,a),e.setRenderTarget(n,2,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,o),e.setRenderTarget(n,3,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,l),e.setRenderTarget(n,4,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,c),n.texture.mipmapsAutoUpdate=b,e.setRenderTarget(n,5,s),g&&e.autoClear===!1&&e.clearDepth(),e.render(t,h),e.setRenderTarget(u,d,f),e.xr.enabled=m,n.texture.needsPMREMUpdate=!0}}class W_ extends Tn{constructor(e=[]){super(),this.isArrayCamera=!0,this.isMultiViewCamera=!1,this.cameras=e,this.perCameraFrustumCulled=!1}}const sd="\\[\\]\\.:\\/",q_=new RegExp("["+sd+"]","g"),rd="[^"+sd+"]",X_="[^"+sd.replace("\\.","")+"]",j_=/((?:WC+[\/:])*)/.source.replace("WC",rd),K_=/(WCOD+)?/.source.replace("WCOD",X_),$_=/(?:\.(WC+)(?:\[(.+)\])?)?/.source.replace("WC",rd),Y_=/\.(WC+)(?:\[(.+)\])?/.source.replace("WC",rd),J_=new RegExp("^"+j_+K_+$_+Y_+"$"),Z_=["material","materials","bones","map"];class Q_{constructor(e,t,n){const s=n||Et.parseTrackName(t);this._targetGroup=e,this._bindings=e.subscribe_(t,s)}getValue(e,t){this.bind();const n=this._targetGroup.nCachedObjects_,s=this._bindings[n];s!==void 0&&s.getValue(e,t)}setValue(e,t){const n=this._bindings;for(let s=this._targetGroup.nCachedObjects_,r=n.length;s!==r;++s)n[s].setValue(e,t)}bind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].bind()}unbind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].unbind()}}class Et{constructor(e,t,n){this.path=t,this.parsedPath=n||Et.parseTrackName(t),this.node=Et.findNode(e,this.parsedPath.nodeName),this.rootNode=e,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}static create(e,t,n){return e&&e.isAnimationObjectGroup?new Et.Composite(e,t,n):new Et(e,t,n)}static sanitizeNodeName(e){return e.replace(/\s/g,"_").replace(q_,"")}static parseTrackName(e){const t=J_.exec(e);if(t===null)throw new Error("THREE.PropertyBinding: Cannot parse trackName: "+e);const n={nodeName:t[2],objectName:t[3],objectIndex:t[4],propertyName:t[5],propertyIndex:t[6]},s=n.nodeName&&n.nodeName.lastIndexOf(".");if(s!==void 0&&s!==-1){const r=n.nodeName.substring(s+1);Z_.indexOf(r)!==-1&&(n.nodeName=n.nodeName.substring(0,s),n.objectName=r)}if(n.propertyName===null||n.propertyName.length===0)throw new Error("THREE.PropertyBinding: can not parse propertyName from trackName: "+e);return n}static findNode(e,t){if(t===void 0||t===""||t==="."||t===-1||t===e.name||t===e.uuid)return e;if(e.skeleton){const n=e.skeleton.getBoneByName(t);if(n!==void 0)return n}if(e.children){const n=function(r){for(let a=0;a<r.length;a++){const o=r[a];if(o.name===t||o.uuid===t)return o;const l=n(o.children);if(l)return l}return null},s=n(e.children);if(s)return s}return null}_getValue_unavailable(){}_setValue_unavailable(){}_getValue_direct(e,t){e[t]=this.targetObject[this.propertyName]}_getValue_array(e,t){const n=this.resolvedProperty;for(let s=0,r=n.length;s!==r;++s)e[t++]=n[s]}_getValue_arrayElement(e,t){e[t]=this.resolvedProperty[this.propertyIndex]}_getValue_toArray(e,t){this.resolvedProperty.toArray(e,t)}_setValue_direct(e,t){this.targetObject[this.propertyName]=e[t]}_setValue_direct_setNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.needsUpdate=!0}_setValue_direct_setMatrixWorldNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_array(e,t){const n=this.resolvedProperty;for(let s=0,r=n.length;s!==r;++s)n[s]=e[t++]}_setValue_array_setNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,r=n.length;s!==r;++s)n[s]=e[t++];this.targetObject.needsUpdate=!0}_setValue_array_setMatrixWorldNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,r=n.length;s!==r;++s)n[s]=e[t++];this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_arrayElement(e,t){this.resolvedProperty[this.propertyIndex]=e[t]}_setValue_arrayElement_setNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.needsUpdate=!0}_setValue_arrayElement_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_fromArray(e,t){this.resolvedProperty.fromArray(e,t)}_setValue_fromArray_setNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.needsUpdate=!0}_setValue_fromArray_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.matrixWorldNeedsUpdate=!0}_getValue_unbound(e,t){this.bind(),this.getValue(e,t)}_setValue_unbound(e,t){this.bind(),this.setValue(e,t)}bind(){let e=this.node;const t=this.parsedPath,n=t.objectName,s=t.propertyName;let r=t.propertyIndex;if(e||(e=Et.findNode(this.rootNode,t.nodeName),this.node=e),this.getValue=this._getValue_unavailable,this.setValue=this._setValue_unavailable,!e){Ge("PropertyBinding: No target node found for track: "+this.path+".");return}if(n){let c=t.objectIndex;switch(n){case"materials":if(!e.material){Ke("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.materials){Ke("PropertyBinding: Can not bind to material.materials as node.material does not have a materials array.",this);return}e=e.material.materials;break;case"bones":if(!e.skeleton){Ke("PropertyBinding: Can not bind to bones as node does not have a skeleton.",this);return}e=e.skeleton.bones;for(let h=0;h<e.length;h++)if(e[h].name===c){c=h;break}break;case"map":if("map"in e){e=e.map;break}if(!e.material){Ke("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.map){Ke("PropertyBinding: Can not bind to material.map as node.material does not have a map.",this);return}e=e.material.map;break;default:if(e[n]===void 0){Ke("PropertyBinding: Can not bind to objectName of node undefined.",this);return}e=e[n]}if(c!==void 0){if(e[c]===void 0){Ke("PropertyBinding: Trying to bind to objectIndex of objectName, but is undefined.",this,e);return}e=e[c]}}const a=e[s];if(a===void 0){const c=t.nodeName;Ke("PropertyBinding: Trying to update property for track: "+c+"."+s+" but it wasn't found.",e);return}let o=this.Versioning.None;this.targetObject=e,e.isMaterial===!0?o=this.Versioning.NeedsUpdate:e.isObject3D===!0&&(o=this.Versioning.MatrixWorldNeedsUpdate);let l=this.BindingType.Direct;if(r!==void 0){if(s==="morphTargetInfluences"){if(!e.geometry){Ke("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.",this);return}if(!e.geometry.morphAttributes){Ke("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.morphAttributes.",this);return}e.morphTargetDictionary[r]!==void 0&&(r=e.morphTargetDictionary[r])}l=this.BindingType.ArrayElement,this.resolvedProperty=a,this.propertyIndex=r}else a.fromArray!==void 0&&a.toArray!==void 0?(l=this.BindingType.HasFromToArray,this.resolvedProperty=a):Array.isArray(a)?(l=this.BindingType.EntireArray,this.resolvedProperty=a):this.propertyName=s;this.getValue=this.GetterByBindingType[l],this.setValue=this.SetterByBindingTypeAndVersioning[l][o]}unbind(){this.node=null,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}}Et.Composite=Q_;Et.prototype.BindingType={Direct:0,EntireArray:1,ArrayElement:2,HasFromToArray:3};Et.prototype.Versioning={None:0,NeedsUpdate:1,MatrixWorldNeedsUpdate:2};Et.prototype.GetterByBindingType=[Et.prototype._getValue_direct,Et.prototype._getValue_array,Et.prototype._getValue_arrayElement,Et.prototype._getValue_toArray];Et.prototype.SetterByBindingTypeAndVersioning=[[Et.prototype._setValue_direct,Et.prototype._setValue_direct_setNeedsUpdate,Et.prototype._setValue_direct_setMatrixWorldNeedsUpdate],[Et.prototype._setValue_array,Et.prototype._setValue_array_setNeedsUpdate,Et.prototype._setValue_array_setMatrixWorldNeedsUpdate],[Et.prototype._setValue_arrayElement,Et.prototype._setValue_arrayElement_setNeedsUpdate,Et.prototype._setValue_arrayElement_setMatrixWorldNeedsUpdate],[Et.prototype._setValue_fromArray,Et.prototype._setValue_fromArray_setNeedsUpdate,Et.prototype._setValue_fromArray_setMatrixWorldNeedsUpdate]];const $f=new Ye;class ad{constructor(e,t,n=0,s=1/0){this.ray=new Br(e,t),this.near=n,this.far=s,this.camera=null,this.layers=new qu,this.params={Mesh:{},Line:{threshold:1},LOD:{},Points:{threshold:1},Sprite:{}}}set(e,t){this.ray.set(e,t)}setFromCamera(e,t){t.isPerspectiveCamera?(this.ray.origin.setFromMatrixPosition(t.matrixWorld),this.ray.direction.set(e.x,e.y,.5).unproject(t).sub(this.ray.origin).normalize(),this.camera=t):t.isOrthographicCamera?(this.ray.origin.set(e.x,e.y,t.projectionMatrix.elements[14]).unproject(t),this.ray.direction.set(0,0,-1).transformDirection(t.matrixWorld),this.camera=t):Ke("Raycaster: Unsupported camera type: "+t.type)}setFromXRController(e){return $f.identity().extractRotation(e.matrixWorld),this.ray.origin.setFromMatrixPosition(e.matrixWorld),this.ray.direction.set(0,0,-1).applyMatrix4($f),this}intersectObject(e,t=!0,n=[]){return lu(e,this,n,t),n.sort(Yf),n}intersectObjects(e,t=!0,n=[]){for(let s=0,r=e.length;s<r;s++)lu(e[s],this,n,t);return n.sort(Yf),n}}function Yf(i,e){return i.distance-e.distance}function lu(i,e,t,n){let s=!0;if(i.layers.test(e.layers)&&i.raycast(e,t)===!1&&(s=!1),s===!0&&n===!0){const r=i.children;for(let a=0,o=r.length;a<o;a++)lu(r[a],e,t,!0)}}class Jf{constructor(e=1,t=0,n=0){this.radius=e,this.phi=t,this.theta=n}set(e,t,n){return this.radius=e,this.phi=t,this.theta=n,this}copy(e){return this.radius=e.radius,this.phi=e.phi,this.theta=e.theta,this}makeSafe(){return this.phi=it(this.phi,1e-6,Math.PI-1e-6),this}setFromVector3(e){return this.setFromCartesianCoords(e.x,e.y,e.z)}setFromCartesianCoords(e,t,n){return this.radius=Math.sqrt(e*e+t*t+n*n),this.radius===0?(this.theta=0,this.phi=0):(this.theta=Math.atan2(e,n),this.phi=Math.acos(it(t/this.radius,-1,1))),this}clone(){return new this.constructor().copy(this)}}class ex extends ps{constructor(e,t=null){super(),this.object=e,this.domElement=t,this.enabled=!0,this.state=-1,this.keys={},this.mouseButtons={LEFT:null,MIDDLE:null,RIGHT:null},this.touches={ONE:null,TWO:null}}connect(e){this.domElement!==null&&this.disconnect(),this.domElement=e}disconnect(){}dispose(){}update(){}}function Zf(i,e,t,n){const s=tx(n);switch(t){case Wm:return i*e;case Ou:return i*e/s.components*s.byteLength;case ku:return i*e/s.components*s.byteLength;case ks:return i*e*2/s.components*s.byteLength;case Bu:return i*e*2/s.components*s.byteLength;case qm:return i*e*3/s.components*s.byteLength;case jn:return i*e*4/s.components*s.byteLength;case zu:return i*e*4/s.components*s.byteLength;case rl:case al:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case ol:case ll:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case Eh:case Rh:return Math.max(i,16)*Math.max(e,8)/4;case Th:case Ah:return Math.max(i,8)*Math.max(e,8)/2;case Ch:case Ph:case Dh:case Nh:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case Lh:case xl:case Ih:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case Fh:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case Uh:return Math.floor((i+4)/5)*Math.floor((e+3)/4)*16;case Oh:return Math.floor((i+4)/5)*Math.floor((e+4)/5)*16;case kh:return Math.floor((i+5)/6)*Math.floor((e+4)/5)*16;case Bh:return Math.floor((i+5)/6)*Math.floor((e+5)/6)*16;case zh:return Math.floor((i+7)/8)*Math.floor((e+4)/5)*16;case Gh:return Math.floor((i+7)/8)*Math.floor((e+5)/6)*16;case Hh:return Math.floor((i+7)/8)*Math.floor((e+7)/8)*16;case Vh:return Math.floor((i+9)/10)*Math.floor((e+4)/5)*16;case Wh:return Math.floor((i+9)/10)*Math.floor((e+5)/6)*16;case qh:return Math.floor((i+9)/10)*Math.floor((e+7)/8)*16;case Xh:return Math.floor((i+9)/10)*Math.floor((e+9)/10)*16;case jh:return Math.floor((i+11)/12)*Math.floor((e+9)/10)*16;case Kh:return Math.floor((i+11)/12)*Math.floor((e+11)/12)*16;case $h:case Yh:case Jh:return Math.ceil(i/4)*Math.ceil(e/4)*16;case Zh:case Qh:return Math.ceil(i/4)*Math.ceil(e/4)*8;case yl:case eu:return Math.ceil(i/4)*Math.ceil(e/4)*16}throw new Error(`Unable to determine texture byte length for ${t} format.`)}function tx(i){switch(i){case En:case zm:return{byteLength:1,components:1};case Ba:case Gm:case $t:return{byteLength:2,components:1};case Fu:case Uu:return{byteLength:2,components:4};case wi:case Iu:case An:return{byteLength:4,components:1};case Hm:case Vm:return{byteLength:4,components:3}}throw new Error(`THREE.TextureUtils: Unknown texture type ${i}.`)}typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("register",{detail:{revision:Nu}}));typeof window<"u"&&(window.__THREE__?Ge("WARNING: Multiple instances of Three.js being imported."):window.__THREE__=Nu);/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */function P0(){let i=null,e=!1,t=null,n=null;function s(r,a){n=i.requestAnimationFrame(s),t(r,a)}return{start:function(){e!==!0&&t!==null&&i!==null&&(n=i.requestAnimationFrame(s),e=!0)},stop:function(){i!==null&&i.cancelAnimationFrame(n),e=!1},setAnimationLoop:function(r){t=r},setContext:function(r){i=r}}}function nx(i){const e=new WeakMap;function t(o,l){const c=o.array,h=o.usage,u=c.byteLength,d=i.createBuffer();i.bindBuffer(l,d),i.bufferData(l,c,h),o.onUploadCallback();let f;if(c instanceof Float32Array)f=i.FLOAT;else if(typeof Float16Array<"u"&&c instanceof Float16Array)f=i.HALF_FLOAT;else if(c instanceof Uint16Array)o.isFloat16BufferAttribute?f=i.HALF_FLOAT:f=i.UNSIGNED_SHORT;else if(c instanceof Int16Array)f=i.SHORT;else if(c instanceof Uint32Array)f=i.UNSIGNED_INT;else if(c instanceof Int32Array)f=i.INT;else if(c instanceof Int8Array)f=i.BYTE;else if(c instanceof Uint8Array)f=i.UNSIGNED_BYTE;else if(c instanceof Uint8ClampedArray)f=i.UNSIGNED_BYTE;else throw new Error("THREE.WebGLAttributes: Unsupported buffer data format: "+c);return{buffer:d,type:f,bytesPerElement:c.BYTES_PER_ELEMENT,version:o.version,size:u}}function n(o,l,c){const h=l.array,u=l.updateRanges;if(i.bindBuffer(c,o),u.length===0)i.bufferSubData(c,0,h);else{u.sort((f,m)=>f.start-m.start);let d=0;for(let f=1;f<u.length;f++){const m=u[d],b=u[f];b.start<=m.start+m.count+1?m.count=Math.max(m.count,b.start+b.count-m.start):(++d,u[d]=b)}u.length=d+1;for(let f=0,m=u.length;f<m;f++){const b=u[f];i.bufferSubData(c,b.start*h.BYTES_PER_ELEMENT,h,b.start,b.count)}l.clearUpdateRanges()}l.onUploadCallback()}function s(o){return o.isInterleavedBufferAttribute&&(o=o.data),e.get(o)}function r(o){o.isInterleavedBufferAttribute&&(o=o.data);const l=e.get(o);l&&(i.deleteBuffer(l.buffer),e.delete(o))}function a(o,l){if(o.isInterleavedBufferAttribute&&(o=o.data),o.isGLBufferAttribute){const h=e.get(o);(!h||h.version<o.version)&&e.set(o,{buffer:o.buffer,type:o.type,bytesPerElement:o.elementSize,version:o.version});return}const c=e.get(o);if(c===void 0)e.set(o,t(o,l));else if(c.version<o.version){if(c.size!==o.array.byteLength)throw new Error("THREE.WebGLAttributes: The size of the buffer attribute's array buffer does not match the original size. Resizing buffer attributes is not supported.");n(c.buffer,o,l),c.version=o.version}}return{get:s,remove:r,update:a}}var ix=`#ifdef USE_ALPHAHASH
	if ( diffuseColor.a < getAlphaHashThreshold( vPosition ) ) discard;
#endif`,sx=`#ifdef USE_ALPHAHASH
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
#endif`,rx=`#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, vAlphaMapUv ).g;
#endif`,ax=`#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`,ox=`#ifdef USE_ALPHATEST
	#ifdef ALPHA_TO_COVERAGE
	diffuseColor.a = smoothstep( alphaTest, alphaTest + fwidth( diffuseColor.a ), diffuseColor.a );
	if ( diffuseColor.a == 0.0 ) discard;
	#else
	if ( diffuseColor.a < alphaTest ) discard;
	#endif
#endif`,lx=`#ifdef USE_ALPHATEST
	uniform float alphaTest;
#endif`,cx=`#ifdef USE_AOMAP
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
#endif`,hx=`#ifdef USE_AOMAP
	uniform sampler2D aoMap;
	uniform float aoMapIntensity;
#endif`,ux=`#ifdef USE_BATCHING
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
#endif`,dx=`#ifdef USE_BATCHING
	mat4 batchingMatrix = getBatchingMatrix( getIndirectIndex( gl_DrawID ) );
#endif`,fx=`vec3 transformed = vec3( position );
#ifdef USE_ALPHAHASH
	vPosition = vec3( position );
#endif`,px=`vec3 objectNormal = vec3( normal );
#ifdef USE_TANGENT
	vec3 objectTangent = vec3( tangent.xyz );
#endif`,mx=`float G_BlinnPhong_Implicit( ) {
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
} // validated`,gx=`#ifdef USE_IRIDESCENCE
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
#endif`,bx=`#ifdef USE_BUMPMAP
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
#endif`,vx=`#if NUM_CLIPPING_PLANES > 0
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
#endif`,_x=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
	uniform vec4 clippingPlanes[ NUM_CLIPPING_PLANES ];
#endif`,xx=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
#endif`,yx=`#if NUM_CLIPPING_PLANES > 0
	vClipPosition = - mvPosition.xyz;
#endif`,Sx=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	diffuseColor *= vColor;
#endif`,Mx=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	varying vec4 vColor;
#endif`,wx=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	varying vec4 vColor;
#endif`,Tx=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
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
#endif`,Ex=`#define PI 3.141592653589793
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
} // validated`,Ax=`vec3 transformedNormal = objectNormal;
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
#endif`,Rx=`#ifdef USE_DISPLACEMENTMAP
	uniform sampler2D displacementMap;
	uniform float displacementScale;
	uniform float displacementBias;
#endif`,Cx=`#ifdef USE_DISPLACEMENTMAP
	transformed += normalize( objectNormal ) * ( texture2D( displacementMap, vDisplacementMapUv ).x * displacementScale + displacementBias );
#endif`,Px=`#ifdef USE_EMISSIVEMAP
	vec4 emissiveColor = texture2D( emissiveMap, vEmissiveMapUv );
	#ifdef DECODE_VIDEO_TEXTURE_EMISSIVE
		emissiveColor = sRGBTransferEOTF( emissiveColor );
	#endif
	totalEmissiveRadiance *= emissiveColor.rgb;
#endif`,Lx=`#ifdef USE_EMISSIVEMAP
	uniform sampler2D emissiveMap;
#endif`,Dx="gl_FragColor = linearToOutputTexel( gl_FragColor );",Nx=`vec4 LinearTransferOETF( in vec4 value ) {
	return value;
}
vec4 sRGBTransferEOTF( in vec4 value ) {
	return vec4( mix( pow( value.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), value.rgb * 0.0773993808, vec3( lessThanEqual( value.rgb, vec3( 0.04045 ) ) ) ), value.a );
}
vec4 sRGBTransferOETF( in vec4 value ) {
	return vec4( mix( pow( value.rgb, vec3( 0.41666 ) ) * 1.055 - vec3( 0.055 ), value.rgb * 12.92, vec3( lessThanEqual( value.rgb, vec3( 0.0031308 ) ) ) ), value.a );
}`,Ix=`#ifdef USE_ENVMAP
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
#endif`,Fx=`#ifdef USE_ENVMAP
	uniform float envMapIntensity;
	uniform mat3 envMapRotation;
	uniform samplerCube envMap;
	#ifdef ENVMAP_TYPE_PMREM
		float roughnessToMip( const in float roughness ) {
			float r = clamp( roughness, 0.0, 1.0 );
			return ENVMAP_MAX_LOD * r * ( 2.0 - r );
		}
	#endif
#endif`,Ux=`#ifdef USE_ENVMAP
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
#endif`,Ox=`#ifdef USE_ENVMAP
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		
		varying vec3 vWorldPosition;
	#else
		varying vec3 vReflect;
		uniform float refractionRatio;
	#endif
#endif`,kx=`#ifdef USE_ENVMAP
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
#endif`,Bx=`#ifdef USE_FOG
	vFogDepth = - mvPosition.z;
#endif`,zx=`#ifdef USE_FOG
	varying float vFogDepth;
#endif`,Gx=`#ifdef USE_FOG
	#ifdef FOG_EXP2
		float fogFactor = 1.0 - exp( - fogDensity * fogDensity * vFogDepth * vFogDepth );
	#else
		float fogFactor = smoothstep( fogNear, fogFar, vFogDepth );
	#endif
	gl_FragColor.rgb = mix( gl_FragColor.rgb, fogColor, fogFactor );
#endif`,Hx=`#ifdef USE_FOG
	uniform vec3 fogColor;
	varying float vFogDepth;
	#ifdef FOG_EXP2
		uniform float fogDensity;
	#else
		uniform float fogNear;
		uniform float fogFar;
	#endif
#endif`,Vx=`#ifdef USE_GRADIENTMAP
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
}`,Wx=`#ifdef USE_LIGHTMAP
	uniform sampler2D lightMap;
	uniform float lightMapIntensity;
#endif`,qx=`LambertMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularStrength = specularStrength;`,Xx=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Lambert`,jx=`uniform bool receiveShadow;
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
#include <lightprobes_pars_fragment>`,Kx=`#ifdef USE_ENVMAP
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
#endif`,$x=`ToonMaterial material;
material.diffuseColor = diffuseColor.rgb;`,Yx=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Toon`,Jx=`BlinnPhongMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularColor = specular;
material.specularShininess = shininess;
material.specularStrength = specularStrength;`,Zx=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_BlinnPhong`,Qx=`PhysicalMaterial material;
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
#endif`,ey=`uniform sampler2D dfgLUT;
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
}`,ty=`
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
#endif`,ny=`#if defined( RE_IndirectDiffuse )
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
#endif`,iy=`#if defined( RE_IndirectDiffuse )
	#if defined( LAMBERT ) || defined( PHONG )
		irradiance += iblIrradiance;
	#endif
	RE_IndirectDiffuse( irradiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif
#if defined( RE_IndirectSpecular )
	RE_IndirectSpecular( radiance, iblIrradiance, clearcoatRadiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif`,sy=`#if NUM_LIGHT_PROBE_GRIDS > 0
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
#endif`,ry=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	gl_FragDepth = vIsPerspective == 0.0 ? gl_FragCoord.z : log2( vFragDepth ) * logDepthBufFC * 0.5;
#endif`,ay=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	uniform float logDepthBufFC;
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,oy=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,ly=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	vFragDepth = 1.0 + gl_Position.w;
	vIsPerspective = float( isPerspectiveMatrix( projectionMatrix ) );
#endif`,cy=`#ifdef USE_MAP
	vec4 sampledDiffuseColor = texture2D( map, vMapUv );
	#ifdef DECODE_VIDEO_TEXTURE
		sampledDiffuseColor = sRGBTransferEOTF( sampledDiffuseColor );
	#endif
	diffuseColor *= sampledDiffuseColor;
#endif`,hy=`#ifdef USE_MAP
	uniform sampler2D map;
#endif`,uy=`#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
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
#endif`,dy=`#if defined( USE_POINTS_UV )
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
#endif`,fy=`float metalnessFactor = metalness;
#ifdef USE_METALNESSMAP
	vec4 texelMetalness = texture2D( metalnessMap, vMetalnessMapUv );
	metalnessFactor *= texelMetalness.b;
#endif`,py=`#ifdef USE_METALNESSMAP
	uniform sampler2D metalnessMap;
#endif`,my=`#ifdef USE_INSTANCING_MORPH
	float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	float morphTargetBaseInfluence = texelFetch( morphTexture, ivec2( 0, gl_InstanceID ), 0 ).r;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		morphTargetInfluences[i] =  texelFetch( morphTexture, ivec2( i + 1, gl_InstanceID ), 0 ).r;
	}
#endif`,gy=`#if defined( USE_MORPHCOLORS )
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
#endif`,by=`#ifdef USE_MORPHNORMALS
	objectNormal *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) objectNormal += getMorph( gl_VertexID, i, 1 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,vy=`#ifdef USE_MORPHTARGETS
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
#endif`,_y=`#ifdef USE_MORPHTARGETS
	transformed *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) transformed += getMorph( gl_VertexID, i, 0 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,xy=`float faceDirection = gl_FrontFacing ? 1.0 : - 1.0;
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
vec3 nonPerturbedNormal = normal;`,yy=`#ifdef USE_NORMALMAP_OBJECTSPACE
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
#endif`,Sy=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,My=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,wy=`#ifndef FLAT_SHADED
	vNormal = normalize( transformedNormal );
	#ifdef USE_TANGENT
		vTangent = normalize( transformedTangent );
		vBitangent = normalize( cross( vNormal, vTangent ) * tangent.w );
		#ifdef FLIP_SIDED
			vBitangent = - vBitangent;
		#endif
	#endif
#endif`,Ty=`#ifdef USE_NORMALMAP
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
#endif`,Ey=`#ifdef USE_CLEARCOAT
	vec3 clearcoatNormal = nonPerturbedNormal;
#endif`,Ay=`#ifdef USE_CLEARCOAT_NORMALMAP
	vec3 clearcoatMapN = texture2D( clearcoatNormalMap, vClearcoatNormalMapUv ).xyz * 2.0 - 1.0;
	clearcoatMapN.xy *= clearcoatNormalScale;
	clearcoatNormal = normalize( tbn2 * clearcoatMapN );
#endif`,Ry=`#ifdef USE_CLEARCOATMAP
	uniform sampler2D clearcoatMap;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform sampler2D clearcoatNormalMap;
	uniform vec2 clearcoatNormalScale;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform sampler2D clearcoatRoughnessMap;
#endif`,Cy=`#ifdef USE_IRIDESCENCEMAP
	uniform sampler2D iridescenceMap;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform sampler2D iridescenceThicknessMap;
#endif`,Py=`#ifdef OPAQUE
diffuseColor.a = 1.0;
#endif
#ifdef USE_TRANSMISSION
diffuseColor.a *= material.transmissionAlpha;
#endif
gl_FragColor = vec4( outgoingLight, diffuseColor.a );`,Ly=`vec3 packNormalToRGB( const in vec3 normal ) {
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
}`,Dy=`#ifdef PREMULTIPLIED_ALPHA
	gl_FragColor.rgb *= gl_FragColor.a;
#endif`,Ny=`vec4 mvPosition = vec4( transformed, 1.0 );
#ifdef USE_BATCHING
	mvPosition = batchingMatrix * mvPosition;
#endif
#ifdef USE_INSTANCING
	mvPosition = instanceMatrix * mvPosition;
#endif
mvPosition = modelViewMatrix * mvPosition;
gl_Position = projectionMatrix * mvPosition;`,Iy=`#ifdef DITHERING
	gl_FragColor.rgb = dithering( gl_FragColor.rgb );
#endif`,Fy=`#ifdef DITHERING
	vec3 dithering( vec3 color ) {
		float grid_position = rand( gl_FragCoord.xy );
		vec3 dither_shift_RGB = vec3( 0.25 / 255.0, -0.25 / 255.0, 0.25 / 255.0 );
		dither_shift_RGB = mix( 2.0 * dither_shift_RGB, -2.0 * dither_shift_RGB, grid_position );
		return color + dither_shift_RGB;
	}
#endif`,Uy=`float roughnessFactor = roughness;
#ifdef USE_ROUGHNESSMAP
	vec4 texelRoughness = texture2D( roughnessMap, vRoughnessMapUv );
	roughnessFactor *= texelRoughness.g;
#endif`,Oy=`#ifdef USE_ROUGHNESSMAP
	uniform sampler2D roughnessMap;
#endif`,ky=`#if NUM_SPOT_LIGHT_COORDS > 0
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
#endif`,By=`#if NUM_SPOT_LIGHT_COORDS > 0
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
#endif`,zy=`#if ( defined( USE_SHADOWMAP ) && ( NUM_DIR_LIGHT_SHADOWS > 0 || NUM_SUN_LIGHT_SHADOWS > 0 || NUM_POINT_LIGHT_SHADOWS > 0 ) ) || ( NUM_SPOT_LIGHT_COORDS > 0 )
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
#endif`,Gy=`float getShadowMask() {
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
}`,Hy=`#ifdef USE_SKINNING
	mat4 boneMatX = getBoneMatrix( skinIndex.x );
	mat4 boneMatY = getBoneMatrix( skinIndex.y );
	mat4 boneMatZ = getBoneMatrix( skinIndex.z );
	mat4 boneMatW = getBoneMatrix( skinIndex.w );
#endif`,Vy=`#ifdef USE_SKINNING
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
#endif`,Wy=`#ifdef USE_SKINNING
	vec4 skinVertex = bindMatrix * vec4( transformed, 1.0 );
	vec4 skinned = vec4( 0.0 );
	skinned += boneMatX * skinVertex * skinWeight.x;
	skinned += boneMatY * skinVertex * skinWeight.y;
	skinned += boneMatZ * skinVertex * skinWeight.z;
	skinned += boneMatW * skinVertex * skinWeight.w;
	transformed = ( bindMatrixInverse * skinned ).xyz;
#endif`,qy=`#ifdef USE_SKINNING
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
#endif`,Xy=`float specularStrength;
#ifdef USE_SPECULARMAP
	vec4 texelSpecular = texture2D( specularMap, vSpecularMapUv );
	specularStrength = texelSpecular.r;
#else
	specularStrength = 1.0;
#endif`,jy=`#ifdef USE_SPECULARMAP
	uniform sampler2D specularMap;
#endif`,Ky=`#if defined( TONE_MAPPING )
	gl_FragColor.rgb = toneMapping( gl_FragColor.rgb );
#endif`,$y=`#ifndef saturate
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
vec3 CustomToneMapping( vec3 color ) { return color; }`,Yy=`#ifdef USE_TRANSMISSION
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
#endif`,Jy=`#ifdef USE_TRANSMISSION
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
#endif`,Zy=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,Qy=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,eS=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,tS=`#if defined( USE_ENVMAP ) || defined( DISTANCE ) || defined ( USE_SHADOWMAP ) || defined ( USE_TRANSMISSION ) || NUM_SPOT_LIGHT_COORDS > 0
	vec4 worldPosition = vec4( transformed, 1.0 );
	#ifdef USE_BATCHING
		worldPosition = batchingMatrix * worldPosition;
	#endif
	#ifdef USE_INSTANCING
		worldPosition = instanceMatrix * worldPosition;
	#endif
	worldPosition = modelMatrix * worldPosition;
#endif`;const nS=`varying vec2 vUv;
uniform mat3 uvTransform;
void main() {
	vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	gl_Position = vec4( position.xy, 1.0, 1.0 );
}`,iS=`uniform sampler2D t2D;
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
}`,sS=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,rS=`uniform float backgroundBlurriness;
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
}`,aS=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,oS=`uniform samplerCube tCube;
uniform float tFlip;
uniform float opacity;
varying vec3 vWorldDirection;
void main() {
	vec4 texColor = textureCube( tCube, vec3( tFlip * vWorldDirection.x, vWorldDirection.yz ) );
	gl_FragColor = texColor;
	gl_FragColor.a *= opacity;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,lS=`#include <common>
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
}`,cS=`#if DEPTH_PACKING == 3200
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
}`,hS=`#define DISTANCE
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
}`,uS=`#define DISTANCE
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
}`,dS=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
}`,fS=`uniform sampler2D tEquirect;
varying vec3 vWorldDirection;
#include <common>
void main() {
	vec3 direction = normalize( vWorldDirection );
	vec2 sampleUV = equirectUv( direction );
	gl_FragColor = texture2D( tEquirect, sampleUV );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,pS=`uniform float scale;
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
}`,mS=`uniform vec3 diffuse;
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
}`,gS=`#include <common>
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
}`,bS=`uniform vec3 diffuse;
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
}`,vS=`#define LAMBERT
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
}`,_S=`#define LAMBERT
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
}`,xS=`#define MATCAP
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
}`,yS=`#define MATCAP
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
}`,SS=`#define NORMAL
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
}`,MS=`#define NORMAL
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
}`,wS=`#define PHONG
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
}`,TS=`#define PHONG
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
}`,ES=`#define STANDARD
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
}`,AS=`#define STANDARD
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
}`,RS=`#define TOON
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
}`,CS=`#define TOON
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
}`,PS=`uniform float size;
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
}`,LS=`uniform vec3 diffuse;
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
}`,DS=`#include <common>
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
}`,NS=`uniform vec3 color;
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
}`,IS=`uniform float rotation;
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
}`,FS=`uniform vec3 diffuse;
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
}`,at={alphahash_fragment:ix,alphahash_pars_fragment:sx,alphamap_fragment:rx,alphamap_pars_fragment:ax,alphatest_fragment:ox,alphatest_pars_fragment:lx,aomap_fragment:cx,aomap_pars_fragment:hx,batching_pars_vertex:ux,batching_vertex:dx,begin_vertex:fx,beginnormal_vertex:px,bsdfs:mx,iridescence_fragment:gx,bumpmap_pars_fragment:bx,clipping_planes_fragment:vx,clipping_planes_pars_fragment:_x,clipping_planes_pars_vertex:xx,clipping_planes_vertex:yx,color_fragment:Sx,color_pars_fragment:Mx,color_pars_vertex:wx,color_vertex:Tx,common:Ex,defaultnormal_vertex:Ax,displacementmap_pars_vertex:Rx,displacementmap_vertex:Cx,emissivemap_fragment:Px,emissivemap_pars_fragment:Lx,colorspace_fragment:Dx,colorspace_pars_fragment:Nx,envmap_fragment:Ix,envmap_common_pars_fragment:Fx,envmap_pars_fragment:Ux,envmap_pars_vertex:Ox,envmap_physical_pars_fragment:Kx,envmap_vertex:kx,fog_vertex:Bx,fog_pars_vertex:zx,fog_fragment:Gx,fog_pars_fragment:Hx,gradientmap_pars_fragment:Vx,lightmap_pars_fragment:Wx,lights_lambert_fragment:qx,lights_lambert_pars_fragment:Xx,lights_pars_begin:jx,lights_toon_fragment:$x,lights_toon_pars_fragment:Yx,lights_phong_fragment:Jx,lights_phong_pars_fragment:Zx,lights_physical_fragment:Qx,lights_physical_pars_fragment:ey,lights_fragment_begin:ty,lights_fragment_maps:ny,lights_fragment_end:iy,lightprobes_pars_fragment:sy,logdepthbuf_fragment:ry,logdepthbuf_pars_fragment:ay,logdepthbuf_pars_vertex:oy,logdepthbuf_vertex:ly,map_fragment:cy,map_pars_fragment:hy,map_particle_fragment:uy,map_particle_pars_fragment:dy,metalnessmap_fragment:fy,metalnessmap_pars_fragment:py,morphinstance_vertex:my,morphcolor_vertex:gy,morphnormal_vertex:by,morphtarget_pars_vertex:vy,morphtarget_vertex:_y,normal_fragment_begin:xy,normal_fragment_maps:yy,normal_pars_fragment:Sy,normal_pars_vertex:My,normal_vertex:wy,normalmap_pars_fragment:Ty,clearcoat_normal_fragment_begin:Ey,clearcoat_normal_fragment_maps:Ay,clearcoat_pars_fragment:Ry,iridescence_pars_fragment:Cy,opaque_fragment:Py,packing:Ly,premultiplied_alpha_fragment:Dy,project_vertex:Ny,dithering_fragment:Iy,dithering_pars_fragment:Fy,roughnessmap_fragment:Uy,roughnessmap_pars_fragment:Oy,shadowmap_pars_fragment:ky,shadowmap_pars_vertex:By,shadowmap_vertex:zy,shadowmask_pars_fragment:Gy,skinbase_vertex:Hy,skinning_pars_vertex:Vy,skinning_vertex:Wy,skinnormal_vertex:qy,specularmap_fragment:Xy,specularmap_pars_fragment:jy,tonemapping_fragment:Ky,tonemapping_pars_fragment:$y,transmission_fragment:Yy,transmission_pars_fragment:Jy,uv_pars_fragment:Zy,uv_pars_vertex:Qy,uv_vertex:eS,worldpos_vertex:tS,background_vert:nS,background_frag:iS,backgroundCube_vert:sS,backgroundCube_frag:rS,cube_vert:aS,cube_frag:oS,depth_vert:lS,depth_frag:cS,distance_vert:hS,distance_frag:uS,equirect_vert:dS,equirect_frag:fS,linedashed_vert:pS,linedashed_frag:mS,meshbasic_vert:gS,meshbasic_frag:bS,meshlambert_vert:vS,meshlambert_frag:_S,meshmatcap_vert:xS,meshmatcap_frag:yS,meshnormal_vert:SS,meshnormal_frag:MS,meshphong_vert:wS,meshphong_frag:TS,meshphysical_vert:ES,meshphysical_frag:AS,meshtoon_vert:RS,meshtoon_frag:CS,points_vert:PS,points_frag:LS,shadow_vert:DS,shadow_frag:NS,sprite_vert:IS,sprite_frag:FS},Pe={common:{diffuse:{value:new Be(16777215)},opacity:{value:1},map:{value:null},mapTransform:{value:new nt},alphaMap:{value:null},alphaMapTransform:{value:new nt},alphaTest:{value:0}},specularmap:{specularMap:{value:null},specularMapTransform:{value:new nt}},envmap:{envMap:{value:null},envMapRotation:{value:new nt},reflectivity:{value:1},ior:{value:1.5},refractionRatio:{value:.98},dfgLUT:{value:null}},aomap:{aoMap:{value:null},aoMapIntensity:{value:1},aoMapTransform:{value:new nt}},lightmap:{lightMap:{value:null},lightMapIntensity:{value:1},lightMapTransform:{value:new nt}},bumpmap:{bumpMap:{value:null},bumpMapTransform:{value:new nt},bumpScale:{value:1}},normalmap:{normalMap:{value:null},normalMapTransform:{value:new nt},normalScale:{value:new re(1,1)}},displacementmap:{displacementMap:{value:null},displacementMapTransform:{value:new nt},displacementScale:{value:1},displacementBias:{value:0}},emissivemap:{emissiveMap:{value:null},emissiveMapTransform:{value:new nt}},metalnessmap:{metalnessMap:{value:null},metalnessMapTransform:{value:new nt}},roughnessmap:{roughnessMap:{value:null},roughnessMapTransform:{value:new nt}},gradientmap:{gradientMap:{value:null}},fog:{fogDensity:{value:25e-5},fogNear:{value:1},fogFar:{value:2e3},fogColor:{value:new Be(16777215)}},lights:{ambientLightColor:{value:[]},lightProbe:{value:[]},sunLights:{value:[],properties:{direction:{},color:{}}},sunLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},sunShadowMatrix:{value:[]},sunShadowCascade:{value:[]},directionalLights:{value:[],properties:{direction:{},color:{}}},directionalLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},directionalShadowMatrix:{value:[]},spotLights:{value:[],properties:{color:{},position:{},direction:{},distance:{},coneCos:{},penumbraCos:{},decay:{}}},spotLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},spotLightMap:{value:[]},spotLightMatrix:{value:[]},pointLights:{value:[],properties:{color:{},position:{},decay:{},distance:{}}},pointLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{},shadowCameraNear:{},shadowCameraFar:{}}},pointShadowMatrix:{value:[]},hemisphereLights:{value:[],properties:{direction:{},skyColor:{},groundColor:{}}},rectAreaLights:{value:[],properties:{color:{},position:{},width:{},height:{}}},ltc_1:{value:null},ltc_2:{value:null},probesSH:{value:[]},probesMin:{value:[]},probesMax:{value:[]},probesResolution:{value:[]}},points:{diffuse:{value:new Be(16777215)},opacity:{value:1},size:{value:1},scale:{value:1},map:{value:null},alphaMap:{value:null},alphaMapTransform:{value:new nt},alphaTest:{value:0},uvTransform:{value:new nt}},sprite:{diffuse:{value:new Be(16777215)},opacity:{value:1},center:{value:new re(.5,.5)},rotation:{value:0},map:{value:null},mapTransform:{value:new nt},alphaMap:{value:null},alphaMapTransform:{value:new nt},alphaTest:{value:0}}},bi={basic:{uniforms:vn([Pe.common,Pe.specularmap,Pe.envmap,Pe.aomap,Pe.lightmap,Pe.fog]),vertexShader:at.meshbasic_vert,fragmentShader:at.meshbasic_frag},lambert:{uniforms:vn([Pe.common,Pe.specularmap,Pe.envmap,Pe.aomap,Pe.lightmap,Pe.emissivemap,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,Pe.fog,Pe.lights,{emissive:{value:new Be(0)},envMapIntensity:{value:1}}]),vertexShader:at.meshlambert_vert,fragmentShader:at.meshlambert_frag},phong:{uniforms:vn([Pe.common,Pe.specularmap,Pe.envmap,Pe.aomap,Pe.lightmap,Pe.emissivemap,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,Pe.fog,Pe.lights,{emissive:{value:new Be(0)},specular:{value:new Be(1118481)},shininess:{value:30},envMapIntensity:{value:1}}]),vertexShader:at.meshphong_vert,fragmentShader:at.meshphong_frag},standard:{uniforms:vn([Pe.common,Pe.envmap,Pe.aomap,Pe.lightmap,Pe.emissivemap,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,Pe.roughnessmap,Pe.metalnessmap,Pe.fog,Pe.lights,{emissive:{value:new Be(0)},roughness:{value:1},metalness:{value:0},envMapIntensity:{value:1}}]),vertexShader:at.meshphysical_vert,fragmentShader:at.meshphysical_frag},toon:{uniforms:vn([Pe.common,Pe.aomap,Pe.lightmap,Pe.emissivemap,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,Pe.gradientmap,Pe.fog,Pe.lights,{emissive:{value:new Be(0)}}]),vertexShader:at.meshtoon_vert,fragmentShader:at.meshtoon_frag},matcap:{uniforms:vn([Pe.common,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,Pe.fog,{matcap:{value:null}}]),vertexShader:at.meshmatcap_vert,fragmentShader:at.meshmatcap_frag},points:{uniforms:vn([Pe.points,Pe.fog]),vertexShader:at.points_vert,fragmentShader:at.points_frag},dashed:{uniforms:vn([Pe.common,Pe.fog,{scale:{value:1},dashSize:{value:1},totalSize:{value:2}}]),vertexShader:at.linedashed_vert,fragmentShader:at.linedashed_frag},depth:{uniforms:vn([Pe.common,Pe.displacementmap]),vertexShader:at.depth_vert,fragmentShader:at.depth_frag},normal:{uniforms:vn([Pe.common,Pe.bumpmap,Pe.normalmap,Pe.displacementmap,{opacity:{value:1}}]),vertexShader:at.meshnormal_vert,fragmentShader:at.meshnormal_frag},sprite:{uniforms:vn([Pe.sprite,Pe.fog]),vertexShader:at.sprite_vert,fragmentShader:at.sprite_frag},background:{uniforms:{uvTransform:{value:new nt},t2D:{value:null},backgroundIntensity:{value:1}},vertexShader:at.background_vert,fragmentShader:at.background_frag},backgroundCube:{uniforms:{envMap:{value:null},backgroundBlurriness:{value:0},backgroundIntensity:{value:1},backgroundRotation:{value:new nt}},vertexShader:at.backgroundCube_vert,fragmentShader:at.backgroundCube_frag},cube:{uniforms:{tCube:{value:null},tFlip:{value:-1},opacity:{value:1}},vertexShader:at.cube_vert,fragmentShader:at.cube_frag},equirect:{uniforms:{tEquirect:{value:null}},vertexShader:at.equirect_vert,fragmentShader:at.equirect_frag},distance:{uniforms:vn([Pe.common,Pe.displacementmap,{referencePosition:{value:new D},nearDistance:{value:1},farDistance:{value:1e3}}]),vertexShader:at.distance_vert,fragmentShader:at.distance_frag},shadow:{uniforms:vn([Pe.lights,Pe.fog,{color:{value:new Be(0)},opacity:{value:1}}]),vertexShader:at.shadow_vert,fragmentShader:at.shadow_frag}};bi.physical={uniforms:vn([bi.standard.uniforms,{clearcoat:{value:0},clearcoatMap:{value:null},clearcoatMapTransform:{value:new nt},clearcoatNormalMap:{value:null},clearcoatNormalMapTransform:{value:new nt},clearcoatNormalScale:{value:new re(1,1)},clearcoatRoughness:{value:0},clearcoatRoughnessMap:{value:null},clearcoatRoughnessMapTransform:{value:new nt},diffuseRoughness:{value:0},diffuseRoughnessMap:{value:null},diffuseRoughnessMapTransform:{value:new nt},dispersion:{value:0},retroreflectivity:{value:0},iridescence:{value:0},iridescenceMap:{value:null},iridescenceMapTransform:{value:new nt},iridescenceIOR:{value:1.3},iridescenceThicknessMinimum:{value:100},iridescenceThicknessMaximum:{value:400},iridescenceThicknessMap:{value:null},iridescenceThicknessMapTransform:{value:new nt},sheen:{value:0},sheenColor:{value:new Be(0)},sheenColorMap:{value:null},sheenColorMapTransform:{value:new nt},sheenRoughness:{value:1},sheenRoughnessMap:{value:null},sheenRoughnessMapTransform:{value:new nt},transmission:{value:0},transmissionMap:{value:null},transmissionMapTransform:{value:new nt},transmissionSamplerSize:{value:new re},transmissionSamplerMap:{value:null},thickness:{value:0},thicknessMap:{value:null},thicknessMapTransform:{value:new nt},attenuationDistance:{value:0},attenuationColor:{value:new Be(0)},specularColor:{value:new Be(1,1,1)},specularColorMap:{value:null},specularColorMapTransform:{value:new nt},specularIntensity:{value:1},specularIntensityMap:{value:null},specularIntensityMapTransform:{value:new nt},anisotropyVector:{value:new re},anisotropyMap:{value:null},anisotropyMapTransform:{value:new nt}}]),vertexShader:at.meshphysical_vert,fragmentShader:at.meshphysical_frag};const zo={r:0,b:0,g:0},US=new Ye,L0=new nt;L0.set(-1,0,0,0,1,0,0,0,1);function OS(i,e,t,n,s,r){const a=new Be(0);let o=s===!0?0:1,l,c,h=null,u=0,d=null;function f(x){let y=x.isScene===!0?x.background:null;if(y&&y.isTexture){const v=x.backgroundBlurriness>0;y=e.get(y,v)}return y}function m(x){let y=!1;const v=f(x);v===null?g(a,o):v&&v.isColor&&(g(v,1),y=!0);const M=i.xr.getEnvironmentBlendMode();M==="additive"?t.buffers.color.setClear(0,0,0,1,r):M==="alpha-blend"&&t.buffers.color.setClear(0,0,0,0,r),(i.autoClear||y)&&(t.buffers.depth.setTest(!0),t.buffers.depth.setMask(!0),t.buffers.color.setMask(!0),i.clear(i.autoClearColor,i.autoClearDepth,i.autoClearStencil))}function b(x,y){const v=f(y);v&&v.isCubeTexture?(c===void 0&&(c=new ht(new oi(1,1,1),new kt({name:"BackgroundCubeMaterial",uniforms:Fr(bi.backgroundCube.uniforms),vertexShader:bi.backgroundCube.vertexShader,fragmentShader:bi.backgroundCube.fragmentShader,side:mn,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),c.geometry.deleteAttribute("normal"),c.geometry.deleteAttribute("uv"),c.onBeforeRender=function(M,w,_){this.matrixWorld.copyPosition(_.matrixWorld)},Object.defineProperty(c.material,"envMap",{get:function(){return this.uniforms.envMap.value}}),n.update(c)),c.material.uniforms.envMap.value=v,c.material.uniforms.backgroundBlurriness.value=y.backgroundBlurriness,c.material.uniforms.backgroundIntensity.value=y.backgroundIntensity,c.material.uniforms.backgroundRotation.value.setFromMatrix4(US.makeRotationFromEuler(y.backgroundRotation)).transpose(),v.isRenderTargetTexture===!1&&c.material.uniforms.backgroundRotation.value.premultiply(L0),c.material.toneMapped=ut.getTransfer(v.colorSpace)!==Tt,(h!==v||u!==v.version||d!==i.toneMapping)&&(c.material.needsUpdate=!0,h=v,u=v.version,d=i.toneMapping),c.layers.enableAll(),x.unshift(c,c.geometry,c.material,0,0,null)):v&&v.isTexture&&(l===void 0&&(l=new ht(new Jn(2,2),new kt({name:"BackgroundMaterial",uniforms:Fr(bi.background.uniforms),vertexShader:bi.background.vertexShader,fragmentShader:bi.background.fragmentShader,side:hs,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),l.geometry.deleteAttribute("normal"),Object.defineProperty(l.material,"map",{get:function(){return this.uniforms.t2D.value}}),n.update(l)),l.material.uniforms.t2D.value=v,l.material.uniforms.backgroundIntensity.value=y.backgroundIntensity,l.material.toneMapped=ut.getTransfer(v.colorSpace)!==Tt,v.matrixAutoUpdate===!0&&v.updateMatrix(),l.material.uniforms.uvTransform.value.copy(v.matrix),(h!==v||u!==v.version||d!==i.toneMapping)&&(l.material.needsUpdate=!0,h=v,u=v.version,d=i.toneMapping),l.layers.enableAll(),x.unshift(l,l.geometry,l.material,0,0,null))}function g(x,y){x.getRGB(zo,w0(i)),t.buffers.color.setClear(zo.r,zo.g,zo.b,y,r)}function p(){c!==void 0&&(c.geometry.dispose(),c.material.dispose(),c=void 0),l!==void 0&&(l.geometry.dispose(),l.material.dispose(),l=void 0)}return{getClearColor:function(){return a},setClearColor:function(x,y=1){a.set(x),o=y,g(a,o)},getClearAlpha:function(){return o},setClearAlpha:function(x){o=x,g(a,o)},render:m,addToRenderList:b,dispose:p}}function kS(i,e){const t=i.getParameter(i.MAX_VERTEX_ATTRIBS),n={},s=d(null);let r=s,a=!1;function o(R,N,I,C,U){let B=!1;const H=u(R,C,I,N);r!==H&&(r=H,c(r.object)),B=f(R,C,I,U),B&&m(R,C,I,U),U!==null&&e.update(U,i.ELEMENT_ARRAY_BUFFER),(B||a)&&(a=!1,v(R,N,I,C),U!==null&&i.bindBuffer(i.ELEMENT_ARRAY_BUFFER,e.get(U).buffer))}function l(){return i.createVertexArray()}function c(R){return i.bindVertexArray(R)}function h(R){return i.deleteVertexArray(R)}function u(R,N,I,C){const U=C.wireframe===!0;let B=n[N.id];B===void 0&&(B={},n[N.id]=B);const H=R.isInstancedMesh===!0?R.id:0;let J=B[H];J===void 0&&(J={},B[H]=J);let G=J[I.id];G===void 0&&(G={},J[I.id]=G);let j=G[U];return j===void 0&&(j=d(l()),G[U]=j),j}function d(R){const N=[],I=[],C=[];for(let U=0;U<t;U++)N[U]=0,I[U]=0,C[U]=0;return{geometry:null,program:null,wireframe:!1,newAttributes:N,enabledAttributes:I,attributeDivisors:C,object:R,attributes:{},index:null}}function f(R,N,I,C){const U=r.attributes,B=N.attributes;let H=0;const J=I.getAttributes();for(const G in J)if(J[G].location>=0){const Y=U[G];let pe=B[G];if(pe===void 0&&(G==="instanceMatrix"&&R.instanceMatrix&&(pe=R.instanceMatrix),G==="instanceColor"&&R.instanceColor&&(pe=R.instanceColor)),Y===void 0||Y.attribute!==pe||pe&&Y.data!==pe.data)return!0;H++}return r.attributesNum!==H||r.index!==C}function m(R,N,I,C){const U={},B=N.attributes;let H=0;const J=I.getAttributes();for(const G in J)if(J[G].location>=0){let Y=B[G];Y===void 0&&(G==="instanceMatrix"&&R.instanceMatrix&&(Y=R.instanceMatrix),G==="instanceColor"&&R.instanceColor&&(Y=R.instanceColor));const pe={};pe.attribute=Y,Y&&Y.data&&(pe.data=Y.data),U[G]=pe,H++}r.attributes=U,r.attributesNum=H,r.index=C}function b(){const R=r.newAttributes;for(let N=0,I=R.length;N<I;N++)R[N]=0}function g(R){p(R,0)}function p(R,N){const I=r.newAttributes,C=r.enabledAttributes,U=r.attributeDivisors;I[R]=1,C[R]===0&&(i.enableVertexAttribArray(R),C[R]=1),U[R]!==N&&(i.vertexAttribDivisor(R,N),U[R]=N)}function x(){const R=r.newAttributes,N=r.enabledAttributes;for(let I=0,C=N.length;I<C;I++)N[I]!==R[I]&&(i.disableVertexAttribArray(I),N[I]=0)}function y(R,N,I,C,U,B,H){H===!0?i.vertexAttribIPointer(R,N,I,U,B):i.vertexAttribPointer(R,N,I,C,U,B)}function v(R,N,I,C){b();const U=C.attributes,B=I.getAttributes(),H=N.defaultAttributeValues;for(const J in B){const G=B[J];if(G.location>=0){let j=U[J];if(j===void 0&&(J==="instanceMatrix"&&R.instanceMatrix&&(j=R.instanceMatrix),J==="instanceColor"&&R.instanceColor&&(j=R.instanceColor)),j!==void 0){const Y=j.normalized,pe=j.itemSize,he=e.get(j);if(he===void 0)continue;const V=he.buffer,ce=he.type,Me=he.bytesPerElement,Re=ce===i.INT||ce===i.UNSIGNED_INT||j.gpuType===Iu;if(j.isInterleavedBufferAttribute){const de=j.data,me=de.isInterleavedBuffer===!0?de.stride:de.itemSize,te=j.offset;if(de.isInstancedInterleavedBuffer||de.isInstancedBufferAttribute){for(let se=0;se<G.locationSize;se++)p(G.location+se,de.meshPerAttribute);R.isInstancedMesh!==!0&&C._maxInstanceCount===void 0&&(C._maxInstanceCount=de.meshPerAttribute*de.count)}else for(let se=0;se<G.locationSize;se++)g(G.location+se);i.bindBuffer(i.ARRAY_BUFFER,V);for(let se=0;se<G.locationSize;se++)y(G.location+se,pe/G.locationSize,ce,Y,me*Me,(te+pe/G.locationSize*se)*Me,Re)}else{if(j.isInstancedBufferAttribute){for(let de=0;de<G.locationSize;de++)p(G.location+de,j.meshPerAttribute);R.isInstancedMesh!==!0&&C._maxInstanceCount===void 0&&(C._maxInstanceCount=j.meshPerAttribute*j.count)}else for(let de=0;de<G.locationSize;de++)g(G.location+de);i.bindBuffer(i.ARRAY_BUFFER,V);for(let de=0;de<G.locationSize;de++)y(G.location+de,pe/G.locationSize,ce,Y,pe*Me,pe/G.locationSize*de*Me,Re)}}else if(H!==void 0){const Y=H[J];if(Y!==void 0)switch(Y.length){case 2:i.vertexAttrib2fv(G.location,Y);break;case 3:i.vertexAttrib3fv(G.location,Y);break;case 4:i.vertexAttrib4fv(G.location,Y);break;default:i.vertexAttrib1fv(G.location,Y)}}}}x()}function M(){L();for(const R in n){const N=n[R];for(const I in N){const C=N[I];for(const U in C){const B=C[U];for(const H in B)h(B[H].object),delete B[H];delete C[U]}}delete n[R]}}function w(R){if(n[R.id]===void 0)return;const N=n[R.id];for(const I in N){const C=N[I];for(const U in C){const B=C[U];for(const H in B)h(B[H].object),delete B[H];delete C[U]}}delete n[R.id]}function _(R){for(const N in n){const I=n[N];for(const C in I){const U=I[C];if(U[R.id]===void 0)continue;const B=U[R.id];for(const H in B)h(B[H].object),delete B[H];delete U[R.id]}}}function S(R){for(const N in n){const I=n[N],C=R.isInstancedMesh===!0?R.id:0,U=I[C];if(U!==void 0){for(const B in U){const H=U[B];for(const J in H)h(H[J].object),delete H[J];delete U[B]}delete I[C],Object.keys(I).length===0&&delete n[N]}}}function L(){A(),a=!0,r!==s&&(r=s,c(r.object))}function A(){s.geometry=null,s.program=null,s.wireframe=!1}return{setup:o,reset:L,resetDefaultState:A,dispose:M,releaseStatesOfGeometry:w,releaseStatesOfObject:S,releaseStatesOfProgram:_,initAttributes:b,enableAttribute:g,disableUnusedAttributes:x}}function BS(i,e,t){let n;function s(l){n=l}function r(l,c){i.drawArrays(n,l,c),t.update(c,n,1)}function a(l,c,h){h!==0&&(i.drawArraysInstanced(n,l,c,h),t.update(c,n,h))}function o(l,c,h){if(h===0)return;e.get("WEBGL_multi_draw").multiDrawArraysWEBGL(n,l,0,c,0,h);let d=0;for(let f=0;f<h;f++)d+=c[f];t.update(d,n,1)}this.setMode=s,this.render=r,this.renderInstances=a,this.renderMultiDraw=o}function zS(i,e,t,n){let s;function r(){if(s!==void 0)return s;if(e.has("EXT_texture_filter_anisotropic")===!0){const _=e.get("EXT_texture_filter_anisotropic");s=i.getParameter(_.MAX_TEXTURE_MAX_ANISOTROPY_EXT)}else s=0;return s}function a(_){return!(_!==jn&&n.convert(_)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_FORMAT))}function o(_){const S=_===$t&&(e.has("EXT_color_buffer_half_float")||e.has("EXT_color_buffer_float"));return!(_!==En&&_!==An&&!S&&n.convert(_)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_TYPE))}function l(_){if(_==="highp"){if(i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.HIGH_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.HIGH_FLOAT).precision>0)return"highp";_="mediump"}return _==="mediump"&&i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.MEDIUM_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.MEDIUM_FLOAT).precision>0?"mediump":"lowp"}let c=t.precision!==void 0?t.precision:"highp";const h=l(c);h!==c&&(Ge("WebGLRenderer:",c,"not supported, using",h,"instead."),c=h);const u=t.reversedDepthBuffer===!0&&e.has("EXT_clip_control"),d=t.logarithmicDepthBuffer===!0&&u===!1;t.reversedDepthBuffer===!0&&u===!1&&Ge("WebGLRenderer: Unable to use reversed depth buffer due to missing EXT_clip_control extension. Fallback to default depth buffer."),t.logarithmicDepthBuffer===!0&&u===!0&&Ge("WebGLRenderer: Logarithmic depth buffer is ignored when reversed depth buffer is enabled.");const f=i.getParameter(i.MAX_TEXTURE_IMAGE_UNITS),m=i.getParameter(i.MAX_VERTEX_TEXTURE_IMAGE_UNITS),b=i.getParameter(i.MAX_TEXTURE_SIZE),g=i.getParameter(i.MAX_CUBE_MAP_TEXTURE_SIZE),p=i.getParameter(i.MAX_VERTEX_ATTRIBS),x=i.getParameter(i.MAX_VERTEX_UNIFORM_VECTORS),y=i.getParameter(i.MAX_VARYING_VECTORS),v=i.getParameter(i.MAX_FRAGMENT_UNIFORM_VECTORS),M=i.getParameter(i.MAX_SAMPLES),w=i.getParameter(i.SAMPLES);return{isWebGL2:!0,getMaxAnisotropy:r,getMaxPrecision:l,textureFormatReadable:a,textureTypeReadable:o,precision:c,logarithmicDepthBuffer:d,reversedDepthBuffer:u,maxTextures:f,maxVertexTextures:m,maxTextureSize:b,maxCubemapSize:g,maxAttributes:p,maxVertexUniforms:x,maxVaryings:y,maxFragmentUniforms:v,maxSamples:M,samples:w}}function GS(i){const e=this;let t=null,n=0,s=!1,r=!1;const a=new Gi,o=new nt,l={value:null,needsUpdate:!1};this.uniform=l,this.numPlanes=0,this.numIntersection=0,this.init=function(u,d){const f=u.length!==0||d||n!==0||s;return s=d,n=u.length,f},this.beginShadows=function(){r=!0,h(null)},this.endShadows=function(){r=!1},this.setGlobalState=function(u,d){t=h(u,d,0)},this.setState=function(u,d,f){const m=u.clippingPlanes,b=u.clipIntersection,g=u.clipShadows,p=i.get(u);if(!s||m===null||m.length===0||r&&!g)r?h(null):c();else{const x=r?0:n,y=x*4;let v=p.clippingState||null;l.value=v,v=h(m,d,y,f);for(let M=0;M!==y;++M)v[M]=t[M];p.clippingState=v,this.numIntersection=b?this.numPlanes:0,this.numPlanes+=x}};function c(){l.value!==t&&(l.value=t,l.needsUpdate=n>0),e.numPlanes=n,e.numIntersection=0}function h(u,d,f,m){const b=u!==null?u.length:0;let g=null;if(b!==0){if(g=l.value,m!==!0||g===null){const p=f+b*4,x=d.matrixWorldInverse;o.getNormalMatrix(x),(g===null||g.length<p)&&(g=new Float32Array(p));for(let y=0,v=f;y!==b;++y,v+=4)a.copy(u[y]).applyMatrix4(x,o),a.normal.toArray(g,v),g[v+3]=a.constant}l.value=g,l.needsUpdate=!0}return e.numPlanes=b,e.numIntersection=0,g}}class od extends yn{constructor(e=1,t={}){super(e,e,t),this.isWebGLCubeRenderTarget=!0;const n={width:e,height:e,depth:1},s=[n,n,n,n,n,n];this.texture=new u0(s),this._setTextureOptions(t),this.texture.isRenderTargetTexture=!0}fromEquirectangularTexture(e,t){this.texture.type=t.type,this.texture.colorSpace=t.colorSpace,this.texture.generateMipmaps=t.generateMipmaps,this.texture.minFilter=t.minFilter,this.texture.magFilter=t.magFilter;const n={uniforms:{tEquirect:{value:null}},vertexShader:`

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
			`},s=new oi(5,5,5),r=new kt({name:"CubemapFromEquirect",uniforms:Fr(n.uniforms),vertexShader:n.vertexShader,fragmentShader:n.fragmentShader,side:mn,blending:wn});r.uniforms.tEquirect.value=t;const a=new ht(s,r),o=t.minFilter;return t.minFilter===ri&&(t.minFilter=Bt),new ou(1,10,this).update(e,a),t.minFilter=o,a.geometry.dispose(),a.material.dispose(),this}clear(e,t=!0,n=!0,s=!0){const r=e.getRenderTarget();for(let a=0;a<6;a++)e.setRenderTarget(this,a),e.clear(t,n,s);e.setRenderTarget(r)}}const Qf=256,HS=3,VS=20,D0=256,N0=16,WS=3,qS=new D,XS=new Be;class Cl{constructor(e){this._renderer=e,this._cubeSize=0,this._sourceTarget=null,this._cubeCamera=new ou(1,10,null),this._boxMesh=new ht(new oi(5,5,5),null),this._cubemapMaterial=null,this._equirectMaterial=null,this._blurMaterial=null,this._ggxMaterial=null,this._integrationMaterial=null}fromScene(e,t=0,n=.1,s=100,r={}){const{size:a=256,position:o=qS}=r,l=this._renderer;this._setSize(a);const c=this._allocateTarget(),h=this._getSourceTarget(!0);t>0&&(h.texture.mipmapsAutoUpdate=!1);const u=l.autoClear,d=l.autoClearColor,f=l.autoClearDepth,m=l.autoClearStencil,b=e.background;l.autoClear=!0,l.autoClearColor=!0,l.autoClearDepth=!0,l.autoClearStencil=!0,b===null&&(e.background=l.getClearColor(XS));const g=new ou(n,s,h);return g.position.copy(o),g.update(l,e),l.autoClear=u,l.autoClearColor=d,l.autoClearDepth=f,l.autoClearStencil=m,e.background=b,t>0&&(h.texture.mipmapsAutoUpdate=!0,this._blur(c,t)),this._applyPMREM(c),c}fromEquirectangular(e,t=null){return this._fromTexture(e,t)}fromCubemap(e,t=null){return this._fromTexture(e,t)}compileCubemapShader(){this._cubemapMaterial===null&&(this._cubemapMaterial=np(),this._compileMaterial(this._cubemapMaterial))}compileEquirectangularShader(){this._equirectMaterial===null&&(this._equirectMaterial=tp(),this._compileMaterial(this._equirectMaterial))}dispose(){this._sourceTarget!==null&&this._sourceTarget.dispose(),this._cubemapMaterial!==null&&this._cubemapMaterial.dispose(),this._equirectMaterial!==null&&this._equirectMaterial.dispose(),this._blurMaterial!==null&&this._blurMaterial.dispose(),this._ggxMaterial!==null&&this._ggxMaterial.dispose(),this._integrationMaterial!==null&&this._integrationMaterial.dispose(),this._boxMesh.geometry.dispose()}static lodToRoughness(e,t){return t>0?1-Math.sqrt(1-e/t):0}_setSize(e){this._cubeSize=Math.max(Qf,Zm(e))}_fromTexture(e,t){e.mapping===Us||e.mapping===Oa?this._setSize(e.image.length===0?Qf:e.image[0].width||e.image[0].image.width):this._setSize(e.image.width/4);const n=t||this._allocateTarget();return this._textureToCubemap(e),this._applyPMREM(n),n}_allocateTarget(){const e=this._cubeSize,t=ep(e,!1,!1),n=Math.log2(e)-HS;for(let s=0;s<=n;s++)t.texture.mipmaps.push({width:e>>s,height:e>>s});return t.texture.name="PMREM",t.texture.isPMREMTexture=!0,t}_getSourceTarget(e=!1){const t=this._cubeSize,n=this._sourceTarget;return(n===null||n.width!==t||e&&n.depthBuffer===!1)&&(n!==null&&n.dispose(),this._sourceTarget=ep(t,!0,e)),this._sourceTarget}_compileMaterial(e){this._boxMesh.material=e,this._renderer.compile(this._boxMesh,this._cubeCamera.children[0])}_renderCube(e,t,n){const s=this._boxMesh,r=this._cubeCamera;s.material=n,r.renderTarget=e,r.activeMipmapLevel=t;const a=e.width>>t;e.viewport.set(0,0,a,a),r.update(this._renderer,s),e.viewport.set(0,0,e.width,e.height)}_textureToCubemap(e){let t;e.mapping===Us||e.mapping===Oa?(this._cubemapMaterial===null&&(this._cubemapMaterial=np()),t=this._cubemapMaterial,t.uniforms.flipEnvMap.value=e.isRenderTargetTexture===!1?-1:1):(this._equirectMaterial===null&&(this._equirectMaterial=tp()),t=this._equirectMaterial),t.uniforms.envMap.value=e,this._renderCube(this._getSourceTarget(),0,t)}_applyPMREM(e){this._ggxMaterial===null&&(this._ggxMaterial=jS(),this._integrationMaterial=KS());const t=this._cubeSize,n=e.texture.mipmaps.length-1,s=this._ggxMaterial.uniforms;s.envMap.value=this._sourceTarget.texture;const r=this._integrationMaterial.uniforms;r.envMap.value=this._sourceTarget.texture,r.sourceLod.value=Math.log2(t/N0);for(let a=0;a<=n;a++){const o=Cl.lodToRoughness(a,n);if(a>n-WS)r.roughness.value=o,this._renderCube(e,a,this._integrationMaterial);else{const l=o>0?Math.log2(t)+.5*Math.log2(6/(D0*Math.pow(o,4)))+.5:0;s.roughness.value=o,s.lodBias.value=l,this._renderCube(e,a,this._ggxMaterial)}}}_blur(e,t){this._blurMaterial===null&&(this._blurMaterial=$S());const n=this._blurMaterial,s=n.uniforms,r=this._sourceTarget;s.sigma.value=Math.min(t,Math.PI)/Math.SQRT2,s.envMap.value=r.texture,this._renderCube(e,0,n),s.envMap.value=e.texture,this._renderCube(r,0,n)}}function ep(i,e,t){return new od(i,{minFilter:ri,generateMipmaps:e,type:$t,colorSpace:Cn,depthBuffer:t})}function ro(i,e,t){return new kt({name:i,uniforms:e,vertexShader:at.cube_vert,fragmentShader:t,side:mn,blending:wn,depthTest:!1,depthWrite:!1})}function jS(){return ro("PMREMGGXConvolution",{envMap:{value:null},roughness:{value:0},lodBias:{value:0}},`

		#define GGX_SAMPLES ${D0}u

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
	`)}function KS(){return ro("PMREMGGXIntegration",{envMap:{value:null},roughness:{value:0},sourceLod:{value:0},sourceSize:{value:N0}},`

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
	`)}function $S(){return ro("PMREMSphericalGaussianBlur",{envMap:{value:null},sigma:{value:0}},`

		#define SAMPLES ${VS}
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
	`)}function tp(){return ro("PMREMEquirectangularToCubemap",{envMap:{value:null}},`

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
	`)}function np(){return ro("PMREMCubemapToCubemap",{envMap:{value:null},flipEnvMap:{value:-1}},`

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float flipEnvMap;

		void main() {

			gl_FragColor = vec4( textureCube( envMap, vec3( flipEnvMap * vWorldDirection.x, vWorldDirection.yz ) ).rgb, 1.0 );

		}
	`)}function YS(i){let e=new WeakMap,t=new WeakMap,n=null;function s(d,f=!1){return d==null?null:f?a(d):r(d)}function r(d){if(d&&d.isTexture){const f=d.mapping;if(f===Ta||f===lc)if(e.has(d)){const m=e.get(d).texture;return o(m,d.mapping)}else{const m=d.image;if(m&&m.height>0){const b=new od(m.height);return b.fromEquirectangularTexture(i,d),e.set(d,b),d.addEventListener("dispose",c),o(b.texture,d.mapping)}else return null}}return d}function a(d){if(d&&d.isTexture&&d.isPMREMTexture!==!0){const f=d.mapping,m=f===Ta||f===lc,b=f===Us||f===Oa;if(m||b){let g=t.get(d);const p=g!==void 0?g.texture.pmremVersion:0;if(d.isRenderTargetTexture&&d.pmremVersion!==p)return n===null&&(n=new Cl(i)),g=m?n.fromEquirectangular(d,g):n.fromCubemap(d,g),g.texture.pmremVersion=d.pmremVersion,t.set(d,g),g.texture;if(g!==void 0)return g.texture;{const x=d.image;return m&&x&&x.height>0||b&&x&&l(x)?(n===null&&(n=new Cl(i)),g=m?n.fromEquirectangular(d):n.fromCubemap(d),g.texture.pmremVersion=d.pmremVersion,t.set(d,g),d.addEventListener("dispose",h),g.texture):null}}}return d}function o(d,f){return f===Ta?d.mapping=Us:f===lc&&(d.mapping=Oa),d}function l(d){let f=0;const m=6;for(let b=0;b<m;b++)d[b]!==void 0&&f++;return f===m}function c(d){const f=d.target;f.removeEventListener("dispose",c);const m=e.get(f);m!==void 0&&(e.delete(f),m.dispose())}function h(d){const f=d.target;f.removeEventListener("dispose",h);const m=t.get(f);m!==void 0&&(t.delete(f),m.dispose())}function u(){e=new WeakMap,t=new WeakMap,n!==null&&(n.dispose(),n=null)}return{get:s,dispose:u}}function JS(i){const e={};function t(n){if(e[n]!==void 0)return e[n];const s=i.getExtension(n);return e[n]=s,s}return{has:function(n){return t(n)!==null},init:function(){t("EXT_color_buffer_float"),t("WEBGL_clip_cull_distance"),t("OES_texture_float_linear"),t("EXT_color_buffer_half_float"),t("WEBGL_multisampled_render_to_texture"),t("WEBGL_render_shared_exponent")},get:function(n){const s=t(n);return s===null&&Mr("WebGLRenderer: "+n+" extension not supported."),s}}}function ZS(i,e,t,n){const s={},r=new WeakMap,a=new FinalizationRegistry(m=>delete s[m]);function o(m){l(m.target)}function l(m){m.index!==null&&e.remove(m.index);for(const g in m.attributes)e.remove(m.attributes[g]);m.removeEventListener("dispose",o),delete s[m.id],a.unregister(m);const b=r.get(m);b&&(e.remove(b),r.delete(m)),n.releaseStatesOfGeometry(m),m.isInstancedBufferGeometry===!0&&delete m._maxInstanceCount,t.memory.geometries--}function c(m,b){return s[b.id]!==void 0||(b.addEventListener("dispose",o),s[b.id]=new WeakRef(b),a.register(b,b.id,b),t.memory.geometries++),b}function h(m){const b=m.attributes;for(const g in b)e.update(b[g],i.ARRAY_BUFFER)}function u(m){const b=m.index,g=m.attributes.position;let p=0;if(g===void 0)return;const x=b!==null?b.array.length:g.array.length/3-1,y=g.count>=65535?n0:t0,v=new y(Math.ceil(x/3)*6,1),M=v.array;if(b!==null){const _=b.array;p=b.version;for(let S=0,L=0;S<x;S+=3){const A=_[S+0],R=_[S+1],N=_[S+2];M[L++]=A,M[L++]=R,M[L++]=R,M[L++]=N,M[L++]=N,M[L++]=A}}else{p=g.version;for(let _=0,S=0;_<x;_+=3){const L=_+0,A=_+1,R=_+2;M[S++]=L,M[S++]=A,M[S++]=A,M[S++]=R,M[S++]=R,M[S++]=L}}v.version=p;const w=r.get(m);w&&e.remove(w),r.set(m,v)}function d(m){const b=r.get(m);if(b){const g=m.index;g!==null&&b.version<g.version&&u(m)}else u(m);return r.get(m)}function f(){for(const m in s){const b=s[m].deref();b!==void 0&&l(b)}}return{get:c,update:h,getWireframeAttribute:d,dispose:f}}function QS(i,e,t){let n;function s(u){n=u}let r,a;function o(u){r=u.type,a=u.bytesPerElement}function l(u,d){i.drawElements(n,d,r,u*a),t.update(d,n,1)}function c(u,d,f){f!==0&&(i.drawElementsInstanced(n,d,r,u*a,f),t.update(d,n,f))}function h(u,d,f){if(f===0)return;e.get("WEBGL_multi_draw").multiDrawElementsWEBGL(n,d,0,r,u,0,f);let b=0;for(let g=0;g<f;g++)b+=d[g];t.update(b,n,1)}this.setMode=s,this.setIndex=o,this.render=l,this.renderInstances=c,this.renderMultiDraw=h}function e2(i){const e={geometries:0,textures:0},t={frame:0,calls:0,triangles:0,points:0,lines:0};function n(r,a,o){switch(t.calls++,a){case i.TRIANGLES:t.triangles+=o*(r/3);break;case i.LINES:t.lines+=o*(r/2);break;case i.LINE_STRIP:t.lines+=o*(r-1);break;case i.LINE_LOOP:t.lines+=o*r;break;case i.POINTS:t.points+=o*r;break;default:Ke("WebGLInfo: Unknown draw mode:",a);break}}function s(){t.calls=0,t.triangles=0,t.points=0,t.lines=0}return{memory:e,render:t,programs:null,autoReset:!0,reset:s,update:n}}function t2(i,e,t){const n=new WeakMap,s=new Lt;function r(a,o,l){const c=a.morphTargetInfluences,h=o.morphAttributes.position||o.morphAttributes.normal||o.morphAttributes.color,u=h!==void 0?h.length:0;let d=n.get(o);if(d===void 0||d.count!==u){let L=function(){_.dispose(),n.delete(o),o.removeEventListener("dispose",L)};d!==void 0&&d.texture.dispose();const f=o.morphAttributes.position!==void 0,m=o.morphAttributes.normal!==void 0,b=o.morphAttributes.color!==void 0,g=o.morphAttributes.position||[],p=o.morphAttributes.normal||[],x=o.morphAttributes.color||[];let y=0;f===!0&&(y=1),m===!0&&(y=2),b===!0&&(y=3);let v=o.attributes.position.count*y,M=1;v>e.maxTextureSize&&(M=Math.ceil(v/e.maxTextureSize),v=e.maxTextureSize);const w=new Float32Array(v*M*4*u),_=new Qm(w,v,M,u);_.type=An,_.needsUpdate=!0;const S=y*4;for(let A=0;A<u;A++){const R=g[A],N=p[A],I=x[A],C=v*M*4*A;for(let U=0;U<R.count;U++){const B=U*S;f===!0&&(s.fromBufferAttribute(R,U),w[C+B+0]=s.x,w[C+B+1]=s.y,w[C+B+2]=s.z,w[C+B+3]=0),m===!0&&(s.fromBufferAttribute(N,U),w[C+B+4]=s.x,w[C+B+5]=s.y,w[C+B+6]=s.z,w[C+B+7]=0),b===!0&&(s.fromBufferAttribute(I,U),w[C+B+8]=s.x,w[C+B+9]=s.y,w[C+B+10]=s.z,w[C+B+11]=I.itemSize===4?s.w:1)}}d={count:u,texture:_,size:new re(v,M)},n.set(o,d),o.addEventListener("dispose",L)}if(a.isInstancedMesh===!0&&a.morphTexture!==null)l.getUniforms().setValue(i,"morphTexture",a.morphTexture,t);else{let f=0;for(let b=0;b<c.length;b++)f+=c[b];const m=o.morphTargetsRelative?1:1-f;l.getUniforms().setValue(i,"morphTargetBaseInfluence",m),l.getUniforms().setValue(i,"morphTargetInfluences",c)}l.getUniforms().setValue(i,"morphTargetsTexture",d.texture,t),l.getUniforms().setValue(i,"morphTargetsTextureSize",d.size)}return{update:r}}function n2(i,e,t,n,s){let r=new WeakMap;function a(c){const h=s.render.frame,u=c.geometry,d=e.get(c,u);if(r.get(d)!==h&&(e.update(d),r.set(d,h)),c.isInstancedMesh&&(c.hasEventListener("dispose",l)===!1&&c.addEventListener("dispose",l),r.get(c)!==h&&(t.update(c.instanceMatrix,i.ARRAY_BUFFER),c.instanceColor!==null&&t.update(c.instanceColor,i.ARRAY_BUFFER),r.set(c,h))),c.isSkinnedMesh){const f=c.skeleton;r.get(f)!==h&&(f.update(),r.set(f,h))}return d}function o(){r=new WeakMap}function l(c){const h=c.target;h.removeEventListener("dispose",l),n.releaseStatesOfObject(h),t.remove(h.instanceMatrix),h.instanceColor!==null&&t.remove(h.instanceColor)}return{update:a,dispose:o}}const i2={[Nm]:"LINEAR_TONE_MAPPING",[Im]:"REINHARD_TONE_MAPPING",[Fm]:"CINEON_TONE_MAPPING",[Ua]:"ACES_FILMIC_TONE_MAPPING",[_l]:"AGX_TONE_MAPPING",[Om]:"NEUTRAL_TONE_MAPPING",[Um]:"CUSTOM_TONE_MAPPING"};function s2(i,e,t,n,s,r){const a=new yn(e,t,{type:i,depthBuffer:s,stencilBuffer:r,samples:n?4:0,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,resolveDepthBuffer:!1,resolveStencilBuffer:!1});let o=null,l=null,c=null;const h=new Gt;h.setAttribute("position",new xt([-1,3,0,-1,-1,0,3,-1,0],3)),h.setAttribute("uv",new xt([0,2,0,0,2,0],2));const u=new v_({uniforms:{tDiffuse:{value:null}},vertexShader:`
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
			}`,depthTest:!1,depthWrite:!1}),d=new ht(h,u),f=new Xl(-1,1,1,-1,0,1);let m=null,b=null,g=!1,p,x=null,y=[],v=!1;this.setSize=function(M,w){a.setSize(M,w),o!==null&&o.setSize(M,w),l!==null&&l.setSize(M,w);for(let _=0;_<y.length;_++){const S=y[_];S.setSize&&S.setSize(M,w)}},this.setEffects=function(M){y=M,v=y.length>0&&y[0].isRenderPass===!0;const w=a.width,_=a.height;y.length>0&&o===null&&(o=new yn(w,_,{type:$t,depthBuffer:!1,stencilBuffer:!1}),l=new yn(w,_,{type:$t,depthBuffer:!1,stencilBuffer:!1}));const S=s===!0&&y.some(L=>L.needsDepthTexture===!0);S!==(a.depthTexture!==null)&&(S===!0&&c===null&&(c=new zs(w,_),r===!0&&(c.format=Wi,c.type=Os)),a.dispose(),a.depthTexture=S?c:null,a.resolveDepthBuffer=S,a.storeMultisampledDepthBuffer=S);for(let L=0;L<y.length;L++){const A=y[L];A.setSize&&A.setSize(w,_),S&&A.needsDepthTexture===!0&&A.setDepthTexture&&A.setDepthTexture(c)}},this.begin=function(M,w){if(g||M.toneMapping===Ki&&y.length===0)return!1;if(x=w,w!==null){const _=w.width,S=w.height;(a.width!==_||a.height!==S)&&this.setSize(_,S)}return v===!1&&M.setRenderTarget(a),p=M.toneMapping,M.toneMapping=Ki,!0},this.hasRenderPass=function(){return v},this.end=function(M,w){M.toneMapping=p,g=!0;let _=a,S=o;for(let L=0;L<y.length;L++){const A=y[L];A.enabled!==!1&&(A.render(M,S,_,w),A.needsSwap!==!1&&(_=S,S=S===o?l:o))}if(m!==M.outputColorSpace||b!==M.toneMapping){m=M.outputColorSpace,b=M.toneMapping,u.defines={},ut.getTransfer(m)===Tt&&(u.defines.SRGB_TRANSFER="");const L=i2[b];L&&(u.defines[L]=""),u.needsUpdate=!0}u.uniforms.tDiffuse.value=_.texture,M.setRenderTarget(x),M.render(d,f),x=null,g=!1},this.isCompositing=function(){return g},this.dispose=function(){a.dispose(),o!==null&&o.dispose(),l!==null&&l.dispose(),h.dispose(),u.dispose()}}const I0=new Wt,F0=new zs(1,1),U0=new d0(1),O0=new Qm,k0=new lv,B0=new u0,ip=[],sp=[],rp=new Float32Array(16),ap=new Float32Array(9),op=new Float32Array(4);function Vr(i,e,t){const n=i[0];if(n<=0||n>0)return i;const s=e*t;let r=ip[s];if(r===void 0&&(r=new Float32Array(s),ip[s]=r),e!==0){n.toArray(r,0);for(let a=1,o=0;a!==e;++a)o+=t,i[a].toArray(r,o)}return r}function Yt(i,e){if(i.length!==e.length)return!1;for(let t=0,n=i.length;t<n;t++)if(i[t]!==e[t])return!1;return!0}function Jt(i,e){for(let t=0,n=e.length;t<n;t++)i[t]=e[t]}function jl(i,e){let t=sp[e];t===void 0&&(t=new Int32Array(e),sp[e]=t);for(let n=0;n!==e;++n)t[n]=i.allocateTextureUnit();return t}function r2(i,e){const t=this.cache;t[0]!==e&&(i.uniform1f(this.addr,e),t[0]=e)}function a2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2f(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Yt(t,e))return;i.uniform2fv(this.addr,e),Jt(t,e)}}function o2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3f(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else if(e.r!==void 0)(t[0]!==e.r||t[1]!==e.g||t[2]!==e.b)&&(i.uniform3f(this.addr,e.r,e.g,e.b),t[0]=e.r,t[1]=e.g,t[2]=e.b);else{if(Yt(t,e))return;i.uniform3fv(this.addr,e),Jt(t,e)}}function l2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4f(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Yt(t,e))return;i.uniform4fv(this.addr,e),Jt(t,e)}}function c2(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Yt(t,e))return;i.uniformMatrix2fv(this.addr,!1,e),Jt(t,e)}else{if(Yt(t,n))return;op.set(n),i.uniformMatrix2fv(this.addr,!1,op),Jt(t,n)}}function h2(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Yt(t,e))return;i.uniformMatrix3fv(this.addr,!1,e),Jt(t,e)}else{if(Yt(t,n))return;ap.set(n),i.uniformMatrix3fv(this.addr,!1,ap),Jt(t,n)}}function u2(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Yt(t,e))return;i.uniformMatrix4fv(this.addr,!1,e),Jt(t,e)}else{if(Yt(t,n))return;rp.set(n),i.uniformMatrix4fv(this.addr,!1,rp),Jt(t,n)}}function d2(i,e){const t=this.cache;t[0]!==e&&(i.uniform1i(this.addr,e),t[0]=e)}function f2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2i(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Yt(t,e))return;i.uniform2iv(this.addr,e),Jt(t,e)}}function p2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3i(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Yt(t,e))return;i.uniform3iv(this.addr,e),Jt(t,e)}}function m2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4i(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Yt(t,e))return;i.uniform4iv(this.addr,e),Jt(t,e)}}function g2(i,e){const t=this.cache;t[0]!==e&&(i.uniform1ui(this.addr,e),t[0]=e)}function b2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2ui(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Yt(t,e))return;i.uniform2uiv(this.addr,e),Jt(t,e)}}function v2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3ui(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Yt(t,e))return;i.uniform3uiv(this.addr,e),Jt(t,e)}}function _2(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4ui(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Yt(t,e))return;i.uniform4uiv(this.addr,e),Jt(t,e)}}function Kl(i){return i.version===0&&(i.compareFunction=$m,i.needsUpdate=!0),i}function x2(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let r;this.type===i.SAMPLER_2D_SHADOW?r=Kl(F0):r=I0,t.setTexture2D(e||r,s)}function y2(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture3D(e||k0,s)}function S2(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let r;this.type===i.SAMPLER_CUBE_SHADOW?r=Kl(U0):r=B0,t.setTextureCube(e||r,s)}function M2(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture2DArray(e||O0,s)}function w2(i){switch(i){case 5126:return r2;case 35664:return a2;case 35665:return o2;case 35666:return l2;case 35674:return c2;case 35675:return h2;case 35676:return u2;case 5124:case 35670:return d2;case 35667:case 35671:return f2;case 35668:case 35672:return p2;case 35669:case 35673:return m2;case 5125:return g2;case 36294:return b2;case 36295:return v2;case 36296:return _2;case 35678:case 36198:case 36298:case 36306:case 35682:return x2;case 35679:case 36299:case 36307:return y2;case 35680:case 36300:case 36308:case 36293:return S2;case 36289:case 36303:case 36311:case 36292:return M2}}function T2(i,e){i.uniform1fv(this.addr,e)}function E2(i,e){const t=Vr(e,this.size,2);i.uniform2fv(this.addr,t)}function A2(i,e){const t=Vr(e,this.size,3);i.uniform3fv(this.addr,t)}function R2(i,e){const t=Vr(e,this.size,4);i.uniform4fv(this.addr,t)}function C2(i,e){const t=Vr(e,this.size,4);i.uniformMatrix2fv(this.addr,!1,t)}function P2(i,e){const t=Vr(e,this.size,9);i.uniformMatrix3fv(this.addr,!1,t)}function L2(i,e){const t=Vr(e,this.size,16);i.uniformMatrix4fv(this.addr,!1,t)}function D2(i,e){i.uniform1iv(this.addr,e)}function N2(i,e){i.uniform2iv(this.addr,e)}function I2(i,e){i.uniform3iv(this.addr,e)}function F2(i,e){i.uniform4iv(this.addr,e)}function U2(i,e){i.uniform1uiv(this.addr,e)}function O2(i,e){i.uniform2uiv(this.addr,e)}function k2(i,e){i.uniform3uiv(this.addr,e)}function B2(i,e){i.uniform4uiv(this.addr,e)}function z2(i,e,t){const n=this.cache,s=e.length,r=jl(t,s);Yt(n,r)||(i.uniform1iv(this.addr,r),Jt(n,r));let a;this.type===i.SAMPLER_2D_SHADOW?a=Kl(F0):a=I0;for(let o=0;o!==s;++o)t.setTexture2D(e[o]||a,r[o])}function G2(i,e,t){const n=this.cache,s=e.length,r=jl(t,s);Yt(n,r)||(i.uniform1iv(this.addr,r),Jt(n,r));for(let a=0;a!==s;++a)t.setTexture3D(e[a]||k0,r[a])}function H2(i,e,t){const n=this.cache,s=e.length,r=jl(t,s);Yt(n,r)||(i.uniform1iv(this.addr,r),Jt(n,r));let a;this.type===i.SAMPLER_CUBE_SHADOW?a=Kl(U0):a=B0;for(let o=0;o!==s;++o)t.setTextureCube(e[o]||a,r[o])}function V2(i,e,t){const n=this.cache,s=e.length,r=jl(t,s);Yt(n,r)||(i.uniform1iv(this.addr,r),Jt(n,r));for(let a=0;a!==s;++a)t.setTexture2DArray(e[a]||O0,r[a])}function W2(i){switch(i){case 5126:return T2;case 35664:return E2;case 35665:return A2;case 35666:return R2;case 35674:return C2;case 35675:return P2;case 35676:return L2;case 5124:case 35670:return D2;case 35667:case 35671:return N2;case 35668:case 35672:return I2;case 35669:case 35673:return F2;case 5125:return U2;case 36294:return O2;case 36295:return k2;case 36296:return B2;case 35678:case 36198:case 36298:case 36306:case 35682:return z2;case 35679:case 36299:case 36307:return G2;case 35680:case 36300:case 36308:case 36293:return H2;case 36289:case 36303:case 36311:case 36292:return V2}}class q2{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.setValue=w2(t.type)}}class X2{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.size=t.size,this.setValue=W2(t.type)}}class j2{constructor(e){this.id=e,this.seq=[],this.map={}}setValue(e,t,n){const s=this.seq;for(let r=0,a=s.length;r!==a;++r){const o=s[r];o.setValue(e,t[o.id],n)}}}const zc=/(\w+)(\])?(\[|\.)?/g;function lp(i,e){i.seq.push(e),i.map[e.id]=e}function K2(i,e,t){const n=i.name,s=n.length;for(zc.lastIndex=0;;){const r=zc.exec(n),a=zc.lastIndex;let o=r[1];const l=r[2]==="]",c=r[3];if(l&&(o=o|0),c===void 0||c==="["&&a+2===s){lp(t,c===void 0?new q2(o,i,e):new X2(o,i,e));break}else{let u=t.map[o];u===void 0&&(u=new j2(o),lp(t,u)),t=u}}}class cl{constructor(e,t){this.seq=[],this.map={};const n=e.getProgramParameter(t,e.ACTIVE_UNIFORMS);for(let a=0;a<n;++a){const o=e.getActiveUniform(t,a),l=e.getUniformLocation(t,o.name);K2(o,l,this)}const s=[],r=[];for(const a of this.seq)a.type===e.SAMPLER_2D_SHADOW||a.type===e.SAMPLER_CUBE_SHADOW||a.type===e.SAMPLER_2D_ARRAY_SHADOW?s.push(a):r.push(a);s.length>0&&(this.seq=s.concat(r))}setValue(e,t,n,s){const r=this.map[t];r!==void 0&&r.setValue(e,n,s)}setOptional(e,t,n){const s=t[n];s!==void 0&&this.setValue(e,n,s)}static upload(e,t,n,s){for(let r=0,a=t.length;r!==a;++r){const o=t[r],l=n[o.id];l.needsUpdate!==!1&&o.setValue(e,l.value,s)}}static seqWithValue(e,t){const n=[];for(let s=0,r=e.length;s!==r;++s){const a=e[s];a.id in t&&n.push(a)}return n}}function cp(i,e,t){const n=i.createShader(e);return i.shaderSource(n,t),i.compileShader(n),n}const $2=37297;let Y2=0;function J2(i,e){const t=i.split(`
`),n=[],s=Math.max(e-6,0),r=Math.min(e+6,t.length);for(let a=s;a<r;a++){const o=a+1;n.push(`${o===e?">":" "} ${o}: ${t[a]}`)}return n.join(`
`)}const hp=new nt;function Z2(i){ut._getMatrix(hp,ut.workingColorSpace,i);const e=`mat3( ${hp.elements.map(t=>t.toFixed(4))} )`;switch(ut.getTransfer(i)){case Ml:return[e,"LinearTransferOETF"];case Tt:return[e,"sRGBTransferOETF"];default:return Ge("WebGLProgram: Unsupported color space: ",i),[e,"LinearTransferOETF"]}}function up(i,e,t){const n=i.getShaderParameter(e,i.COMPILE_STATUS),r=(i.getShaderInfoLog(e)||"").trim();if(n&&r==="")return"";const a=/ERROR: 0:(\d+)/.exec(r);if(a){const o=parseInt(a[1]);return t.toUpperCase()+`

`+r+`

`+J2(i.getShaderSource(e),o)}else return r}function Q2(i,e){const t=Z2(e);return[`vec4 ${i}( vec4 value ) {`,`	return ${t[1]}( vec4( ${t[0]} * value.rgb, value.a ) );`,"}"].join(`
`)}const eM={[Nm]:"Linear",[Im]:"Reinhard",[Fm]:"Cineon",[Ua]:"ACESFilmic",[_l]:"AgX",[Om]:"Neutral",[Um]:"Custom"};function tM(i,e){const t=eM[e];return t===void 0?(Ge("WebGLProgram: Unsupported toneMapping:",e),"vec3 "+i+"( vec3 color ) { return LinearToneMapping( color ); }"):"vec3 "+i+"( vec3 color ) { return "+t+"ToneMapping( color ); }"}const Go=new D;function nM(){ut.getLuminanceCoefficients(Go);const i=Go.x.toFixed(4),e=Go.y.toFixed(4),t=Go.z.toFixed(4);return["float luminance( const in vec3 rgb ) {",`	const vec3 weights = vec3( ${i}, ${e}, ${t} );`,"	return dot( weights, rgb );","}"].join(`
`)}function iM(i){return[i.extensionClipCullDistance?"#extension GL_ANGLE_clip_cull_distance : require":"",i.extensionMultiDraw?"#extension GL_ANGLE_multi_draw : require":""].filter(ga).join(`
`)}function sM(i){const e=[];for(const t in i){const n=i[t];n!==!1&&e.push("#define "+t+" "+n)}return e.join(`
`)}function rM(i,e){const t={},n=i.getProgramParameter(e,i.ACTIVE_ATTRIBUTES);for(let s=0;s<n;s++){const r=i.getActiveAttrib(e,s),a=r.name;let o=1;r.type===i.FLOAT_MAT2&&(o=2),r.type===i.FLOAT_MAT3&&(o=3),r.type===i.FLOAT_MAT4&&(o=4),t[a]={type:r.type,location:i.getAttribLocation(e,a),locationSize:o}}return t}function ga(i){return i!==""}function dp(i,e){const t=e.numSpotLightShadows+e.numSpotLightMaps-e.numSpotLightShadowsWithMaps;return i.replace(/NUM_SUN_LIGHTS/g,e.numSunLights).replace(/NUM_DIR_LIGHTS/g,e.numDirLights).replace(/NUM_SPOT_LIGHTS/g,e.numSpotLights).replace(/NUM_SPOT_LIGHT_MAPS/g,e.numSpotLightMaps).replace(/NUM_SPOT_LIGHT_COORDS/g,t).replace(/NUM_RECT_AREA_LIGHTS/g,e.numRectAreaLights).replace(/NUM_POINT_LIGHTS/g,e.numPointLights).replace(/NUM_HEMI_LIGHTS/g,e.numHemiLights).replace(/NUM_SUN_LIGHT_SHADOWS/g,e.numSunLightShadows).replace(/NUM_DIR_LIGHT_SHADOWS/g,e.numDirLightShadows).replace(/NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS/g,e.numSpotLightShadowsWithMaps).replace(/NUM_SPOT_LIGHT_SHADOWS/g,e.numSpotLightShadows).replace(/NUM_POINT_LIGHT_SHADOWS/g,e.numPointLightShadows).replace(/NUM_LIGHT_PROBE_GRIDS/g,e.numLightProbeGrids)}function fp(i,e){return i.replace(/NUM_CLIPPING_PLANES/g,e.numClippingPlanes).replace(/UNION_CLIPPING_PLANES/g,e.numClippingPlanes-e.numClipIntersection)}const aM=/^[ \t]*#include +<([\w\d./]+)>/gm;function cu(i){return i.replace(aM,oM)}function oM(i,e){const t=at[e];if(t===void 0)throw new Error("THREE.WebGLProgram: Can not resolve #include <"+e+">");return cu(t)}const lM=/#pragma unroll_loop_start\s+for\s*\(\s*int\s+i\s*=\s*(\d+)\s*;\s*i\s*<\s*(\d+)\s*;\s*i\s*\+\+\s*\)\s*{([\s\S]+?)}\s+#pragma unroll_loop_end/g;function pp(i){return i.replace(lM,cM)}function cM(i,e,t,n){let s="";for(let r=parseInt(e);r<parseInt(t);r++)s+=n.replace(/\[\s*i\s*\]/g,"[ "+r+" ]").replace(/UNROLLED_LOOP_INDEX/g,r);return s}function mp(i){let e=`precision ${i.precision} float;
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
#define LOW_PRECISION`),e}const hM={[Ma]:"SHADOWMAP_TYPE_PCF",[ua]:"SHADOWMAP_TYPE_VSM"};function uM(i){return hM[i.shadowMapType]||"SHADOWMAP_TYPE_BASIC"}const dM={[Oa]:"ENVMAP_MODE_REFRACTION"};function fM(i){return i.envMap===!1?"ENVMAP_MODE_REFLECTION":dM[i.envMapMode]||"ENVMAP_MODE_REFLECTION"}const pM={[Dm]:"ENVMAP_BLENDING_MULTIPLY",[wb]:"ENVMAP_BLENDING_MIX",[Tb]:"ENVMAP_BLENDING_ADD"};function mM(i){return i.envMap===!1?"ENVMAP_BLENDING_NONE":pM[i.combine]||"ENVMAP_BLENDING_NONE"}function gM(i,e,t,n){const s=i.getContext(),r=t.defines;let a=t.vertexShader,o=t.fragmentShader;const l=uM(t),c=t.envMapPMREM===!0?"ENVMAP_TYPE_PMREM":"ENVMAP_TYPE_CUBE",h=fM(t),u=mM(t),d=iM(t),f=sM(r),m=s.createProgram();let b,g,p=t.glslVersion?"#version "+t.glslVersion+`
`:"";t.isRawShaderMaterial?(b=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(ga).join(`
`),b.length>0&&(b+=`
`),g=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(ga).join(`
`),g.length>0&&(g+=`
`)):(b=[mp(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.extensionClipCullDistance?"#define USE_CLIP_DISTANCE":"",t.batching?"#define USE_BATCHING":"",t.batchingColor?"#define USE_BATCHING_COLOR":"",t.instancing?"#define USE_INSTANCING":"",t.instancingColor?"#define USE_INSTANCING_COLOR":"",t.instancingMorph?"#define USE_INSTANCING_MORPH":"",t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.map?"#define USE_MAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+h:"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.displacementMap?"#define USE_DISPLACEMENTMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.mapUv?"#define MAP_UV "+t.mapUv:"",t.alphaMapUv?"#define ALPHAMAP_UV "+t.alphaMapUv:"",t.lightMapUv?"#define LIGHTMAP_UV "+t.lightMapUv:"",t.aoMapUv?"#define AOMAP_UV "+t.aoMapUv:"",t.emissiveMapUv?"#define EMISSIVEMAP_UV "+t.emissiveMapUv:"",t.bumpMapUv?"#define BUMPMAP_UV "+t.bumpMapUv:"",t.normalMapUv?"#define NORMALMAP_UV "+t.normalMapUv:"",t.displacementMapUv?"#define DISPLACEMENTMAP_UV "+t.displacementMapUv:"",t.metalnessMapUv?"#define METALNESSMAP_UV "+t.metalnessMapUv:"",t.roughnessMapUv?"#define ROUGHNESSMAP_UV "+t.roughnessMapUv:"",t.anisotropyMapUv?"#define ANISOTROPYMAP_UV "+t.anisotropyMapUv:"",t.clearcoatMapUv?"#define CLEARCOATMAP_UV "+t.clearcoatMapUv:"",t.clearcoatNormalMapUv?"#define CLEARCOAT_NORMALMAP_UV "+t.clearcoatNormalMapUv:"",t.clearcoatRoughnessMapUv?"#define CLEARCOAT_ROUGHNESSMAP_UV "+t.clearcoatRoughnessMapUv:"",t.diffuseRoughnessMapUv?"#define DIFFUSE_ROUGHNESSMAP_UV "+t.diffuseRoughnessMapUv:"",t.iridescenceMapUv?"#define IRIDESCENCEMAP_UV "+t.iridescenceMapUv:"",t.iridescenceThicknessMapUv?"#define IRIDESCENCE_THICKNESSMAP_UV "+t.iridescenceThicknessMapUv:"",t.sheenColorMapUv?"#define SHEEN_COLORMAP_UV "+t.sheenColorMapUv:"",t.sheenRoughnessMapUv?"#define SHEEN_ROUGHNESSMAP_UV "+t.sheenRoughnessMapUv:"",t.specularMapUv?"#define SPECULARMAP_UV "+t.specularMapUv:"",t.specularColorMapUv?"#define SPECULAR_COLORMAP_UV "+t.specularColorMapUv:"",t.specularIntensityMapUv?"#define SPECULAR_INTENSITYMAP_UV "+t.specularIntensityMapUv:"",t.transmissionMapUv?"#define TRANSMISSIONMAP_UV "+t.transmissionMapUv:"",t.thicknessMapUv?"#define THICKNESSMAP_UV "+t.thicknessMapUv:"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexNormals?"#define HAS_NORMAL":"",t.vertexColors?"#define USE_COLOR":"",t.vertexAlphas?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.flatShading?"#define FLAT_SHADED":"",t.skinning?"#define USE_SKINNING":"",t.morphTargets?"#define USE_MORPHTARGETS":"",t.morphNormals&&t.flatShading===!1?"#define USE_MORPHNORMALS":"",t.morphColors?"#define USE_MORPHCOLORS":"",t.morphTargetsCount>0?"#define MORPHTARGETS_TEXTURE_STRIDE "+t.morphTextureStride:"",t.morphTargetsCount>0?"#define MORPHTARGETS_COUNT "+t.morphTargetsCount:"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.sizeAttenuation?"#define USE_SIZEATTENUATION":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 modelMatrix;","uniform mat4 modelViewMatrix;","uniform mat4 projectionMatrix;","uniform mat4 viewMatrix;","uniform mat3 normalMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;","#ifdef USE_INSTANCING","	attribute mat4 instanceMatrix;","#endif","#ifdef USE_INSTANCING_COLOR","	attribute vec3 instanceColor;","#endif","#ifdef USE_INSTANCING_MORPH","	uniform sampler2D morphTexture;","#endif","attribute vec3 position;","attribute vec3 normal;","attribute vec2 uv;","#ifdef USE_UV1","	attribute vec2 uv1;","#endif","#ifdef USE_UV2","	attribute vec2 uv2;","#endif","#ifdef USE_UV3","	attribute vec2 uv3;","#endif","#ifdef USE_TANGENT","	attribute vec4 tangent;","#endif","#if defined( USE_COLOR_ALPHA )","	attribute vec4 color;","#elif defined( USE_COLOR )","	attribute vec3 color;","#endif","#ifdef USE_SKINNING","	attribute vec4 skinIndex;","	attribute vec4 skinWeight;","#endif",`
`].filter(ga).join(`
`),g=[mp(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.alphaToCoverage?"#define ALPHA_TO_COVERAGE":"",t.map?"#define USE_MAP":"",t.matcap?"#define USE_MATCAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+c:"",t.envMap?"#define "+h:"",t.envMap?"#define "+u:"",t.envMapPMREM?"#define ENVMAP_MAX_LOD "+t.envMapMaxLod+".0":"",t.envMapPMREM?"#define ENVMAP_SIZE "+t.envMapSize+".0":"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.packedNormalMap?"#define USE_PACKED_NORMALMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoat?"#define USE_CLEARCOAT":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughness?"#define USE_DIFFUSE_ROUGHNESS":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.dispersion?"#define USE_DISPERSION":"",t.retroreflection?"#define USE_RETROREFLECTION":"",t.iridescence?"#define USE_IRIDESCENCE":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaTest?"#define USE_ALPHATEST":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.sheen?"#define USE_SHEEN":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexColors||t.instancingColor?"#define USE_COLOR":"",t.vertexAlphas||t.batchingColor?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.gradientMap?"#define USE_GRADIENTMAP":"",t.flatShading?"#define FLAT_SHADED":"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.premultipliedAlpha?"#define PREMULTIPLIED_ALPHA":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.decodeVideoTexture?"#define DECODE_VIDEO_TEXTURE":"",t.decodeVideoTextureEmissive?"#define DECODE_VIDEO_TEXTURE_EMISSIVE":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 viewMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;",t.toneMapping!==Ki?"#define TONE_MAPPING":"",t.toneMapping!==Ki?at.tonemapping_pars_fragment:"",t.toneMapping!==Ki?tM("toneMapping",t.toneMapping):"",t.dithering?"#define DITHERING":"",t.opaque?"#define OPAQUE":"",at.colorspace_pars_fragment,Q2("linearToOutputTexel",t.outputColorSpace),nM(),t.useDepthPacking?"#define DEPTH_PACKING "+t.depthPacking:"",`
`].filter(ga).join(`
`)),a=cu(a),a=dp(a,t),a=fp(a,t),o=cu(o),o=dp(o,t),o=fp(o,t),a=pp(a),o=pp(o),t.isRawShaderMaterial!==!0&&(p=`#version 300 es
`,b=[d,"#define attribute in","#define varying out","#define texture2D texture"].join(`
`)+`
`+b,g=["#define varying in",t.glslVersion===Zd?"":"layout(location = 0) out highp vec4 pc_fragColor;",t.glslVersion===Zd?"":"#define gl_FragColor pc_fragColor","#define gl_FragDepthEXT gl_FragDepth","#define texture2D texture","#define textureCube texture","#define texture2DProj textureProj","#define texture2DLodEXT textureLod","#define texture2DProjLodEXT textureProjLod","#define textureCubeLodEXT textureLod","#define texture2DGradEXT textureGrad","#define texture2DProjGradEXT textureProjGrad","#define textureCubeGradEXT textureGrad"].join(`
`)+`
`+g);const x=p+b+a,y=p+g+o,v=cp(s,s.VERTEX_SHADER,x),M=cp(s,s.FRAGMENT_SHADER,y);s.attachShader(m,v),s.attachShader(m,M),t.index0AttributeName!==void 0?s.bindAttribLocation(m,0,t.index0AttributeName):t.hasPositionAttribute===!0&&s.bindAttribLocation(m,0,"position"),s.linkProgram(m);function w(A){if(i.debug.checkShaderErrors){const R=s.getProgramInfoLog(m)||"",N=s.getShaderInfoLog(v)||"",I=s.getShaderInfoLog(M)||"",C=R.trim(),U=N.trim(),B=I.trim();let H=!0,J=!0;if(s.getProgramParameter(m,s.LINK_STATUS)===!1)if(H=!1,typeof i.debug.onShaderError=="function")i.debug.onShaderError(s,m,v,M);else{const G=up(s,v,"vertex"),j=up(s,M,"fragment");Ke("WebGLProgram: Shader Error "+s.getError()+" - VALIDATE_STATUS "+s.getProgramParameter(m,s.VALIDATE_STATUS)+`

Material Name: `+A.name+`
Material Type: `+A.type+`

Program Info Log: `+C+`
`+G+`
`+j)}else C!==""?Ge("WebGLProgram: Program Info Log:",C):(U===""||B==="")&&(J=!1);J&&(A.diagnostics={runnable:H,programLog:C,vertexShader:{log:U,prefix:b},fragmentShader:{log:B,prefix:g}})}s.deleteShader(v),s.deleteShader(M),_=new cl(s,m),S=rM(s,m)}let _;this.getUniforms=function(){return _===void 0&&w(this),_};let S;this.getAttributes=function(){return S===void 0&&w(this),S};let L=t.rendererExtensionParallelShaderCompile===!1;return this.isReady=function(){return L===!1&&(L=s.getProgramParameter(m,$2)),L},this.destroy=function(){n.releaseStatesOfProgram(this),s.deleteProgram(m),this.program=void 0},this.type=t.shaderType,this.name=t.shaderName,this.id=Y2++,this.cacheKey=e,this.usedTimes=1,this.program=m,this.vertexShader=v,this.fragmentShader=M,this}let bM=0;class vM{constructor(){this.shaderCache=new Map,this.materialCache=new Map}update(e,t,n){const s=this._getShaderCacheForMaterial(e);return s.has(t)===!1&&(s.add(t),t.usedTimes++),s.has(n)===!1&&(s.add(n),n.usedTimes++),this}remove(e){const t=this.materialCache.get(e);for(const n of t)n.usedTimes--,n.usedTimes===0&&this.shaderCache.delete(n.code);return this.materialCache.delete(e),this}getVertexShaderStage(e){return this._getShaderStage(e.vertexShader)}getFragmentShaderStage(e){return this._getShaderStage(e.fragmentShader)}dispose(){this.shaderCache.clear(),this.materialCache.clear()}_getShaderCacheForMaterial(e){const t=this.materialCache;let n=t.get(e);return n===void 0&&(n=new Set,t.set(e,n)),n}_getShaderStage(e){const t=this.shaderCache;let n=t.get(e);return n===void 0&&(n=new _M(e),t.set(e,n)),n}}class _M{constructor(e){this.id=bM++,this.code=e,this.usedTimes=0}}function xM(i){return i===ks||i===xl||i===yl}function yM(i,e,t,n,s,r){const a=new qu,o=new vM,l=new Set,c=[],h=new Map,u=n.logarithmicDepthBuffer,d={MeshDepthMaterial:"depth",MeshDistanceMaterial:"distance",MeshNormalMaterial:"normal",MeshBasicMaterial:"basic",MeshLambertMaterial:"lambert",MeshPhongMaterial:"phong",MeshToonMaterial:"toon",MeshStandardMaterial:"physical",MeshPhysicalMaterial:"physical",MeshMatcapMaterial:"matcap",LineBasicMaterial:"basic",LineDashedMaterial:"dashed",PointsMaterial:"points",ShadowMaterial:"shadow",SpriteMaterial:"sprite"};function f(_){return l.add(_),_===0?"uv":`uv${_}`}function m(_,S,L,A,R,N){const I=A.fog,C=R.geometry,U=_.isMeshStandardMaterial||_.isMeshLambertMaterial||_.isMeshPhongMaterial?A.environment:null,B=_.isMeshStandardMaterial||_.isMeshLambertMaterial&&!_.envMap||_.isMeshPhongMaterial&&!_.envMap,H=e.get(_.envMap||U,B),J=d[_.type];let G=n.precision;_.precision!==null&&(G=n.getMaxPrecision(_.precision),G!==_.precision&&Ge("WebGLProgram.getParameters:",_.precision,"not supported, using",G,"instead."));const j=C.morphAttributes.position||C.morphAttributes.normal||C.morphAttributes.color,Y=j!==void 0?j.length:0;let pe=0;C.morphAttributes.position!==void 0&&(pe=1),C.morphAttributes.normal!==void 0&&(pe=2),C.morphAttributes.color!==void 0&&(pe=3);let he,V,ce,Me;if(J){const Ce=bi[J];he=Ce.vertexShader,V=Ce.fragmentShader}else{he=_.vertexShader,V=_.fragmentShader;const Ce=o.getVertexShaderStage(_),wt=o.getFragmentShaderStage(_);o.update(_,Ce,wt),ce=Ce.id,Me=wt.id}const Re=i.getRenderTarget(),de=i.state.buffers.depth.getReversed(),me=R.isInstancedMesh===!0,te=R.isBatchedMesh===!0,se=!!_.map,le=!!_.matcap,De=!!H,$=De&&H.isPMREMTexture===!0,ae=!!_.aoMap,oe=!!_.lightMap,_e=!!_.bumpMap&&_.wireframe===!1,ue=!!_.normalMap,je=!!_.displacementMap,Ie=!!_.emissiveMap,Ze=!!_.metalnessMap,tt=!!_.roughnessMap,lt=_.anisotropy>0,O=_.clearcoat>0,mt=_.diffuseRoughness>0,Je=_.dispersion>0,gt=_.retroreflectivity>0,ye=_.iridescence>0,At=_.sheen>0,ze=_.transmission>0,Xe=lt&&!!_.anisotropyMap,P=O&&!!_.clearcoatMap,T=O&&!!_.clearcoatNormalMap,W=O&&!!_.clearcoatRoughnessMap,fe=mt&&!!_.diffuseRoughnessMap,ie=ye&&!!_.iridescenceMap,be=ye&&!!_.iridescenceThicknessMap,Se=At&&!!_.sheenColorMap,Z=At&&!!_.sheenRoughnessMap,ee=!!_.specularMap,ve=!!_.specularColorMap,F=!!_.specularIntensityMap,ne=ze&&!!_.transmissionMap,Q=ze&&!!_.thicknessMap,Te=!!_.gradientMap,xe=!!_.alphaMap,we=_.alphaTest>0,Ve=!!_.alphaHash,rt=!!_.extensions;let ge=Ki;_.toneMapped&&(Re===null||Re.isXRRenderTarget===!0)&&(ge=i.toneMapping);const qe=$?H.isCompressedCubeTexture?H.image[0].mipmaps:H.mipmaps:null,st={shaderID:J,shaderType:_.type,shaderName:_.name,vertexShader:he,fragmentShader:V,defines:_.defines,customVertexShaderID:ce,customFragmentShaderID:Me,isRawShaderMaterial:_.isRawShaderMaterial===!0,glslVersion:_.glslVersion,precision:G,batching:te,batchingColor:te&&R._colorsTexture!==null,instancing:me,instancingColor:me&&R.instanceColor!==null,instancingMorph:me&&R.morphTexture!==null,outputColorSpace:Re===null?i.outputColorSpace:Re.isXRRenderTarget===!0?Re.texture.colorSpace:ut.workingColorSpace,alphaToCoverage:!!_.alphaToCoverage,map:se,matcap:le,envMap:De,envMapMode:De&&H.mapping,envMapPMREM:$,envMapMaxLod:$?qe.length-1:null,envMapSize:$?qe[0].width:null,aoMap:ae,lightMap:oe,bumpMap:_e,normalMap:ue,displacementMap:je,emissiveMap:Ie,normalMapObjectSpace:ue&&_.normalMapType===Pb,normalMapTangentSpace:ue&&_.normalMapType===Sl,packedNormalMap:ue&&_.normalMapType===Sl&&xM(_.normalMap.format),metalnessMap:Ze,roughnessMap:tt,anisotropy:lt,anisotropyMap:Xe,clearcoat:O,clearcoatMap:P,clearcoatNormalMap:T,clearcoatRoughnessMap:W,diffuseRoughness:mt,diffuseRoughnessMap:fe,dispersion:Je,retroreflection:gt,iridescence:ye,iridescenceMap:ie,iridescenceThicknessMap:be,sheen:At,sheenColorMap:Se,sheenRoughnessMap:Z,specularMap:ee,specularColorMap:ve,specularIntensityMap:F,transmission:ze,transmissionMap:ne,thicknessMap:Q,gradientMap:Te,opaque:_.transparent===!1&&_.blending===wa&&_.alphaToCoverage===!1,alphaMap:xe,alphaTest:we,alphaHash:Ve,combine:_.combine,mapUv:se&&f(_.map.channel),aoMapUv:ae&&f(_.aoMap.channel),lightMapUv:oe&&f(_.lightMap.channel),bumpMapUv:_e&&f(_.bumpMap.channel),normalMapUv:ue&&f(_.normalMap.channel),displacementMapUv:je&&f(_.displacementMap.channel),emissiveMapUv:Ie&&f(_.emissiveMap.channel),metalnessMapUv:Ze&&f(_.metalnessMap.channel),roughnessMapUv:tt&&f(_.roughnessMap.channel),anisotropyMapUv:Xe&&f(_.anisotropyMap.channel),clearcoatMapUv:P&&f(_.clearcoatMap.channel),clearcoatNormalMapUv:T&&f(_.clearcoatNormalMap.channel),clearcoatRoughnessMapUv:W&&f(_.clearcoatRoughnessMap.channel),diffuseRoughnessMapUv:fe&&f(_.diffuseRoughnessMap.channel),iridescenceMapUv:ie&&f(_.iridescenceMap.channel),iridescenceThicknessMapUv:be&&f(_.iridescenceThicknessMap.channel),sheenColorMapUv:Se&&f(_.sheenColorMap.channel),sheenRoughnessMapUv:Z&&f(_.sheenRoughnessMap.channel),specularMapUv:ee&&f(_.specularMap.channel),specularColorMapUv:ve&&f(_.specularColorMap.channel),specularIntensityMapUv:F&&f(_.specularIntensityMap.channel),transmissionMapUv:ne&&f(_.transmissionMap.channel),thicknessMapUv:Q&&f(_.thicknessMap.channel),alphaMapUv:xe&&f(_.alphaMap.channel),vertexTangents:!!C.attributes.tangent&&(ue||lt),vertexNormals:!!C.attributes.normal,vertexColors:_.vertexColors,vertexAlphas:_.vertexColors===!0&&!!C.attributes.color&&C.attributes.color.itemSize===4,pointsUvs:R.isPoints===!0&&!!C.attributes.uv&&(se||xe),fog:!!I,useFog:_.fog===!0,fogExp2:!!I&&I.isFogExp2,flatShading:_.wireframe===!1&&(_.flatShading===!0||C.attributes.normal===void 0&&ue===!1&&(_.isMeshLambertMaterial||_.isMeshPhongMaterial||_.isMeshStandardMaterial||_.isMeshPhysicalMaterial)),sizeAttenuation:_.sizeAttenuation===!0,logarithmicDepthBuffer:u,reversedDepthBuffer:de,skinning:R.isSkinnedMesh===!0,hasPositionAttribute:C.attributes.position!==void 0,morphTargets:C.morphAttributes.position!==void 0,morphNormals:C.morphAttributes.normal!==void 0,morphColors:C.morphAttributes.color!==void 0,morphTargetsCount:Y,morphTextureStride:pe,numSunLights:S.sun.length,numDirLights:S.directional.length,numPointLights:S.point.length,numSpotLights:S.spot.length,numSpotLightMaps:S.spotLightMap.length,numRectAreaLights:S.rectArea.length,numHemiLights:S.hemi.length,numSunLightShadows:S.sunShadowMap.length,numDirLightShadows:S.directionalShadowMap.length,numPointLightShadows:S.pointShadowMap.length,numSpotLightShadows:S.spotShadowMap.length,numSpotLightShadowsWithMaps:S.numSpotLightShadowsWithMaps,numLightProbes:S.numLightProbes,numLightProbeGrids:N.filter(Ce=>Ce.texture!==null).length,numClippingPlanes:r.numPlanes,numClipIntersection:r.numIntersection,dithering:_.dithering,shadowMapEnabled:i.shadowMap.enabled&&L.length>0,shadowMapType:i.shadowMap.type,toneMapping:ge,decodeVideoTexture:se&&_.map.isVideoTexture===!0&&ut.getTransfer(_.map.colorSpace)===Tt,decodeVideoTextureEmissive:Ie&&_.emissiveMap.isVideoTexture===!0&&ut.getTransfer(_.emissiveMap.colorSpace)===Tt,premultipliedAlpha:_.premultipliedAlpha,doubleSided:_.side===Un,flipSided:_.side===mn,useDepthPacking:_.depthPacking>=0,depthPacking:_.depthPacking||0,index0AttributeName:_.index0AttributeName,extensionClipCullDistance:rt&&_.extensions.clipCullDistance===!0&&t.has("WEBGL_clip_cull_distance"),extensionMultiDraw:(rt&&_.extensions.multiDraw===!0||te)&&t.has("WEBGL_multi_draw"),rendererExtensionParallelShaderCompile:t.has("KHR_parallel_shader_compile"),customProgramCacheKey:_.customProgramCacheKey()};return st.vertexUv1s=l.has(1),st.vertexUv2s=l.has(2),st.vertexUv3s=l.has(3),l.clear(),st}function b(_){const S=[];if(_.shaderID?S.push(_.shaderID):(S.push(_.customVertexShaderID),S.push(_.customFragmentShaderID)),_.defines!==void 0)for(const L in _.defines)S.push(L),S.push(_.defines[L]);return _.isRawShaderMaterial===!1&&(g(S,_),p(S,_),S.push(i.outputColorSpace)),S.push(_.customProgramCacheKey),S.join()}function g(_,S){_.push(S.precision),_.push(S.outputColorSpace),_.push(S.envMapMode),_.push(S.envMapPMREM),_.push(S.envMapMaxLod),_.push(S.envMapSize),_.push(S.mapUv),_.push(S.alphaMapUv),_.push(S.lightMapUv),_.push(S.aoMapUv),_.push(S.bumpMapUv),_.push(S.normalMapUv),_.push(S.displacementMapUv),_.push(S.emissiveMapUv),_.push(S.metalnessMapUv),_.push(S.roughnessMapUv),_.push(S.anisotropyMapUv),_.push(S.clearcoatMapUv),_.push(S.clearcoatNormalMapUv),_.push(S.clearcoatRoughnessMapUv),_.push(S.diffuseRoughnessMapUv),_.push(S.iridescenceMapUv),_.push(S.iridescenceThicknessMapUv),_.push(S.sheenColorMapUv),_.push(S.sheenRoughnessMapUv),_.push(S.specularMapUv),_.push(S.specularColorMapUv),_.push(S.specularIntensityMapUv),_.push(S.transmissionMapUv),_.push(S.thicknessMapUv),_.push(S.combine),_.push(S.fogExp2),_.push(S.sizeAttenuation),_.push(S.morphTargetsCount),_.push(S.numSunLights),_.push(S.numDirLights),_.push(S.numPointLights),_.push(S.numSpotLights),_.push(S.numSpotLightMaps),_.push(S.numHemiLights),_.push(S.numRectAreaLights),_.push(S.numSunLightShadows),_.push(S.numDirLightShadows),_.push(S.numPointLightShadows),_.push(S.numSpotLightShadows),_.push(S.numSpotLightShadowsWithMaps),_.push(S.numLightProbes),_.push(S.numLightProbeGrids),_.push(S.shadowMapType),_.push(S.toneMapping),_.push(S.numClippingPlanes),_.push(S.numClipIntersection),_.push(S.depthPacking)}function p(_,S){a.disableAll(),S.instancing&&a.enable(0),S.instancingColor&&a.enable(1),S.instancingMorph&&a.enable(2),S.matcap&&a.enable(3),S.envMap&&a.enable(4),S.normalMapObjectSpace&&a.enable(5),S.normalMapTangentSpace&&a.enable(6),S.clearcoat&&a.enable(7),S.iridescence&&a.enable(8),S.alphaTest&&a.enable(9),S.vertexColors&&a.enable(10),S.vertexAlphas&&a.enable(11),S.vertexUv1s&&a.enable(12),S.vertexUv2s&&a.enable(13),S.vertexUv3s&&a.enable(14),S.vertexTangents&&a.enable(15),S.anisotropy&&a.enable(16),S.alphaHash&&a.enable(17),S.batching&&a.enable(18),S.dispersion&&a.enable(19),S.retroreflection&&a.enable(24),S.diffuseRoughness&&a.enable(25),S.batchingColor&&a.enable(20),S.gradientMap&&a.enable(21),S.packedNormalMap&&a.enable(22),S.vertexNormals&&a.enable(23),_.push(a.mask),a.disableAll(),S.fog&&a.enable(0),S.useFog&&a.enable(1),S.flatShading&&a.enable(2),S.logarithmicDepthBuffer&&a.enable(3),S.reversedDepthBuffer&&a.enable(4),S.skinning&&a.enable(5),S.morphTargets&&a.enable(6),S.morphNormals&&a.enable(7),S.morphColors&&a.enable(8),S.premultipliedAlpha&&a.enable(9),S.shadowMapEnabled&&a.enable(10),S.doubleSided&&a.enable(11),S.flipSided&&a.enable(12),S.useDepthPacking&&a.enable(13),S.dithering&&a.enable(14),S.transmission&&a.enable(15),S.sheen&&a.enable(16),S.opaque&&a.enable(17),S.pointsUvs&&a.enable(18),S.decodeVideoTexture&&a.enable(19),S.decodeVideoTextureEmissive&&a.enable(20),S.alphaToCoverage&&a.enable(21),S.numLightProbeGrids>0&&a.enable(22),S.hasPositionAttribute&&a.enable(23),_.push(a.mask)}function x(_){const S=d[_.type];let L;if(S){const A=bi[S];L=Vi.clone(A.uniforms)}else L=_.uniforms;return L}function y(_,S){let L=h.get(S);return L!==void 0?++L.usedTimes:(L=new gM(i,S,_,s),c.push(L),h.set(S,L)),L}function v(_){if(--_.usedTimes===0){const S=c.indexOf(_);c[S]=c[c.length-1],c.pop(),h.delete(_.cacheKey),_.destroy()}}function M(_){o.remove(_)}function w(){o.dispose()}return{getParameters:m,getProgramCacheKey:b,getUniforms:x,acquireProgram:y,releaseProgram:v,releaseShaderCache:M,programs:c,dispose:w}}function SM(){let i=new WeakMap;function e(a){return i.has(a)}function t(a){let o=i.get(a);return o===void 0&&(o={},i.set(a,o)),o}function n(a){i.delete(a)}function s(a,o,l){i.get(a)[o]=l}function r(){i=new WeakMap}return{has:e,get:t,remove:n,update:s,dispose:r}}function MM(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.material.id!==e.material.id?i.material.id-e.material.id:i.materialVariant!==e.materialVariant?i.materialVariant-e.materialVariant:i.z!==e.z?i.z-e.z:i.id-e.id}function gp(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.z!==e.z?e.z-i.z:i.id-e.id}function bp(){const i=[];let e=0;const t=[],n=[],s=[];function r(){e=0,t.length=0,n.length=0,s.length=0}function a(d){let f=0;return d.isInstancedMesh&&(f+=2),d.isSkinnedMesh&&(f+=1),f}function o(d,f,m,b,g,p){let x=i[e];return x===void 0?(x={id:d.id,object:d,geometry:f,material:m,materialVariant:a(d),groupOrder:b,renderOrder:d.renderOrder,z:g,group:p},i[e]=x):(x.id=d.id,x.object=d,x.geometry=f,x.material=m,x.materialVariant=a(d),x.groupOrder=b,x.renderOrder=d.renderOrder,x.z=g,x.group=p),e++,x}function l(d,f,m,b,g,p,x){x.reversedDepth===!0&&(g=-g);const y=o(d,f,m,b,g,p);m.transmission>0?n.push(y):m.transparent===!0?s.push(y):t.push(y)}function c(d,f,m,b,g,p){const x=o(d,f,m,b,g,p);m.transmission>0?n.unshift(x):m.transparent===!0?s.unshift(x):t.unshift(x)}function h(d,f){t.length>1&&t.sort(d||MM),n.length>1&&n.sort(f||gp),s.length>1&&s.sort(f||gp)}function u(){for(let d=e,f=i.length;d<f;d++){const m=i[d];if(m.id===null)break;m.id=null,m.object=null,m.geometry=null,m.material=null,m.group=null}}return{opaque:t,transmissive:n,transparent:s,init:r,push:l,unshift:c,finish:u,sort:h}}function wM(){let i=new WeakMap;function e(n,s){const r=i.get(n);let a;return r===void 0?(a=new bp,i.set(n,[a])):s>=r.length?(a=new bp,r.push(a)):a=r[s],a}function t(){i=new WeakMap}return{get:e,dispose:t}}function TM(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={direction:new D,color:new Be};break;case"SpotLight":t={position:new D,direction:new D,color:new Be,distance:0,coneCos:0,penumbraCos:0,decay:0};break;case"PointLight":t={position:new D,color:new Be,distance:0,decay:0};break;case"HemisphereLight":t={direction:new D,skyColor:new Be,groundColor:new Be};break;case"RectAreaLight":t={color:new Be,position:new D,halfWidth:new D,halfHeight:new D};break}return i[e.id]=t,t}}}function EM(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new re};break;case"SpotLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new re};break;case"PointLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new re,shadowCameraNear:1,shadowCameraFar:1e3};break}return i[e.id]=t,t}}}let AM=0;function RM(i,e){return(e.castShadow?2:0)-(i.castShadow?2:0)+(e.map?1:0)-(i.map?1:0)}function CM(i){const e=new TM,t=EM(),n={version:0,hash:{sunLength:-1,directionalLength:-1,pointLength:-1,spotLength:-1,rectAreaLength:-1,hemiLength:-1,numSunShadows:-1,numDirectionalShadows:-1,numPointShadows:-1,numSpotShadows:-1,numSpotMaps:-1,numLightProbes:-1},ambient:[0,0,0],probe:[],sun:[],sunShadow:[],sunShadowMap:[],sunShadowMatrix:[],sunShadowCascade:[],directional:[],directionalShadow:[],directionalShadowMap:[],directionalShadowMatrix:[],spot:[],spotLightMap:[],spotShadow:[],spotShadowMap:[],spotLightMatrix:[],rectArea:[],rectAreaLTC1:null,rectAreaLTC2:null,point:[],pointShadow:[],pointShadowMap:[],pointShadowMatrix:[],hemi:[],numSpotLightShadowsWithMaps:0,numLightProbes:0};for(let c=0;c<9;c++)n.probe.push(new D);const s=new D,r=new Ye,a=new Ye;function o(c){let h=0,u=0,d=0;for(let N=0;N<9;N++)n.probe[N].set(0,0,0);let f=0,m=0,b=0,g=0,p=0,x=0,y=0,v=0,M=0,w=0,_=0,S=0,L=0,A=0;c.sort(RM);for(let N=0,I=c.length;N<I;N++){const C=c[N],U=C.color,B=C.intensity,H=C.distance;let J=null;if(C.shadow&&C.shadow.map&&(C.shadow.map.texture.format===ks?J=C.shadow.map.texture:J=C.shadow.map.depthTexture||C.shadow.map.texture),C.isAmbientLight)h+=U.r*B,u+=U.g*B,d+=U.b*B;else if(C.isLightProbe){for(let G=0;G<9;G++)n.probe[G].addScaledVector(C.sh.coefficients[G],B);A++}else if(C.isSunLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),C.castShadow){const j=C.shadow,Y=t.get(C);Y.shadowIntensity=j.intensity,Y.shadowBias=j.bias,Y.shadowNormalBias=j.normalBias,Y.shadowRadius=j.radius,Y.shadowMapSize.copy(j.mapSize).multiply(j.getFrameExtents()),n.sunShadow[m]=Y,n.sunShadowMap[m]=J;const pe=j.getViewportCount();for(let he=0;he<pe;he++)n.sunShadowMatrix[b+he]=j.getMatrix(he),n.sunShadowCascade[b+he]=j._cascadeData[he];b+=pe,m++}n.sun[f]=G,f++}else if(C.isDirectionalLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),C.castShadow){const j=C.shadow,Y=t.get(C);Y.shadowIntensity=j.intensity,Y.shadowBias=j.bias,Y.shadowNormalBias=j.normalBias,Y.shadowRadius=j.radius,Y.shadowMapSize=j.mapSize,n.directionalShadow[g]=Y,n.directionalShadowMap[g]=J,n.directionalShadowMatrix[g]=C.shadow.matrix,M++}n.directional[g]=G,g++}else if(C.isSpotLight){const G=e.get(C);G.position.setFromMatrixPosition(C.matrixWorld),G.color.copy(U).multiplyScalar(B),G.distance=H,G.coneCos=Math.cos(C.angle),G.penumbraCos=Math.cos(C.angle*(1-C.penumbra)),G.decay=C.decay,n.spot[x]=G;const j=C.shadow;if(C.map&&(n.spotLightMap[S]=C.map,S++,j.updateMatrices(C),C.castShadow&&L++),n.spotLightMatrix[x]=j.matrix,C.castShadow){const Y=t.get(C);Y.shadowIntensity=j.intensity,Y.shadowBias=j.bias,Y.shadowNormalBias=j.normalBias,Y.shadowRadius=j.radius,Y.shadowMapSize=j.mapSize,n.spotShadow[x]=Y,n.spotShadowMap[x]=J,_++}x++}else if(C.isRectAreaLight){const G=e.get(C);G.color.copy(U).multiplyScalar(B),G.halfWidth.set(C.width*.5,0,0),G.halfHeight.set(0,C.height*.5,0),n.rectArea[y]=G,y++}else if(C.isPointLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),G.distance=C.distance,G.decay=C.decay,C.castShadow){const j=C.shadow,Y=t.get(C);Y.shadowIntensity=j.intensity,Y.shadowBias=j.bias,Y.shadowNormalBias=j.normalBias,Y.shadowRadius=j.radius,Y.shadowMapSize=j.mapSize,Y.shadowCameraNear=j.camera.near,Y.shadowCameraFar=j.camera.far,n.pointShadow[p]=Y,n.pointShadowMap[p]=J,n.pointShadowMatrix[p]=C.shadow.matrix,w++}n.point[p]=G,p++}else if(C.isHemisphereLight){const G=e.get(C);G.skyColor.copy(C.color).multiplyScalar(B),G.groundColor.copy(C.groundColor).multiplyScalar(B),n.hemi[v]=G,v++}}y>0&&(i.has("OES_texture_float_linear")===!0?(n.rectAreaLTC1=Pe.LTC_FLOAT_1,n.rectAreaLTC2=Pe.LTC_FLOAT_2):(n.rectAreaLTC1=Pe.LTC_HALF_1,n.rectAreaLTC2=Pe.LTC_HALF_2)),n.ambient[0]=h,n.ambient[1]=u,n.ambient[2]=d;const R=n.hash;(R.sunLength!==f||R.directionalLength!==g||R.pointLength!==p||R.spotLength!==x||R.rectAreaLength!==y||R.hemiLength!==v||R.numSunShadows!==m||R.numDirectionalShadows!==M||R.numPointShadows!==w||R.numSpotShadows!==_||R.numSpotMaps!==S||R.numLightProbes!==A)&&(n.sun.length=f,n.directional.length=g,n.spot.length=x,n.rectArea.length=y,n.point.length=p,n.hemi.length=v,n.sunShadow.length=m,n.sunShadowMap.length=m,n.sunShadowMatrix.length=b,n.sunShadowCascade.length=b,n.directionalShadow.length=M,n.directionalShadowMap.length=M,n.directionalShadowMatrix.length=M,n.pointShadow.length=w,n.pointShadowMap.length=w,n.pointShadowMatrix.length=w,n.spotShadow.length=_,n.spotShadowMap.length=_,n.spotLightMatrix.length=_+S-L,n.spotLightMap.length=S,n.numSpotLightShadowsWithMaps=L,n.numLightProbes=A,R.sunLength=f,R.directionalLength=g,R.pointLength=p,R.spotLength=x,R.rectAreaLength=y,R.hemiLength=v,R.numSunShadows=m,R.numDirectionalShadows=M,R.numPointShadows=w,R.numSpotShadows=_,R.numSpotMaps=S,R.numLightProbes=A,n.version=AM++)}function l(c,h){let u=0,d=0,f=0,m=0,b=0,g=0;const p=h.matrixWorldInverse;for(let x=0,y=c.length;x<y;x++){const v=c[x];if(v.isSunLight){const M=n.sun[u];M.direction.setFromMatrixPosition(v.matrixWorld),M.direction.transformDirection(p),u++}else if(v.isDirectionalLight){const M=n.directional[d];M.direction.setFromMatrixPosition(v.matrixWorld),s.setFromMatrixPosition(v.target.matrixWorld),M.direction.sub(s),M.direction.transformDirection(p),d++}else if(v.isSpotLight){const M=n.spot[m];M.position.setFromMatrixPosition(v.matrixWorld),M.position.applyMatrix4(p),M.direction.setFromMatrixPosition(v.matrixWorld),s.setFromMatrixPosition(v.target.matrixWorld),M.direction.sub(s),M.direction.transformDirection(p),m++}else if(v.isRectAreaLight){const M=n.rectArea[b];M.position.setFromMatrixPosition(v.matrixWorld),M.position.applyMatrix4(p),a.identity(),r.copy(v.matrixWorld),r.premultiply(p),a.extractRotation(r),M.halfWidth.set(v.width*.5,0,0),M.halfHeight.set(0,v.height*.5,0),M.halfWidth.applyMatrix4(a),M.halfHeight.applyMatrix4(a),b++}else if(v.isPointLight){const M=n.point[f];M.position.setFromMatrixPosition(v.matrixWorld),M.position.applyMatrix4(p),f++}else if(v.isHemisphereLight){const M=n.hemi[g];M.direction.setFromMatrixPosition(v.matrixWorld),M.direction.transformDirection(p),g++}}}return{setup:o,setupView:l,state:n}}function vp(i){const e=new CM(i),t=[],n=[],s=[];function r(u){h.camera=u,t.length=0,n.length=0,s.length=0}function a(u){u.isLightProbeGrid?s.push(u):t.push(u)}function o(u){n.push(u)}function l(){e.setup(t),s.sort((u,d)=>u.priority-d.priority||u.id-d.id)}function c(u){e.setupView(t,u)}const h={lightsArray:t,shadowsArray:n,lightProbeGridArray:s,camera:null,lights:e,transmissionRenderTarget:{},textureUnits:0};return{init:r,state:h,setupLights:l,setupLightsView:c,pushLight:a,pushShadow:o}}function PM(i){let e=new WeakMap;function t(s,r=0){const a=e.get(s);let o;return a===void 0?(o=new vp(i),e.set(s,[o])):r>=a.length?(o=new vp(i),a.push(o)):o=a[r],o}function n(){e=new WeakMap}return{get:t,dispose:n}}const LM=`void main() {
	gl_Position = vec4( position, 1.0 );
}`,DM=`uniform sampler2D shadow_pass;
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
}`,NM=[new D(1,0,0),new D(-1,0,0),new D(0,1,0),new D(0,-1,0),new D(0,0,1),new D(0,0,-1)],IM=[new D(0,-1,0),new D(0,-1,0),new D(0,0,1),new D(0,0,-1),new D(0,-1,0),new D(0,-1,0)],_p=new Ye,sa=new D,Gc=new D;function FM(i,e,t){let n=new Xa;const s=new re,r=new re,a=new Lt,o=new x_,l=new y_,c={},h=t.maxTextureSize,u={[hs]:mn,[mn]:hs,[Un]:Un},d=new kt({defines:{VSM_SAMPLES:8},uniforms:{shadow_pass:{value:null},resolution:{value:new re},radius:{value:4}},vertexShader:LM,fragmentShader:DM}),f=d.clone();f.defines.HORIZONTAL_PASS=1;const m=new Gt;m.setAttribute("position",new Rn(new Float32Array([-1,-1,.5,3,-1,.5,-1,3,.5]),3));const b=new ht(m,d),g=this;this.enabled=!1,this.autoUpdate=!0,this.needsUpdate=!1,this.type=Ma;let p=this.type;this.render=function(w,_,S){if(g.enabled===!1||g.autoUpdate===!1&&g.needsUpdate===!1||w.length===0)return;this.type===cb&&(Ge("WebGLShadowMap: PCFSoftShadowMap has been removed. Using PCFShadowMap instead."),this.type=Ma);const L=i.getRenderTarget(),A=i.getActiveCubeFace(),R=i.getActiveMipmapLevel(),N=i.state;N.setBlending(wn),N.buffers.depth.getReversed()===!0?N.buffers.color.setClear(0,0,0,0):N.buffers.color.setClear(1,1,1,1),N.buffers.depth.setTest(!0),N.setScissorTest(!1);const I=p!==this.type;I&&_.traverse(function(C){C.material&&(Array.isArray(C.material)?C.material.forEach(U=>U.needsUpdate=!0):C.material.needsUpdate=!0)});for(let C=0,U=w.length;C<U;C++){const B=w[C],H=B.shadow;if(H===void 0){Ge("WebGLShadowMap:",B,"has no shadow.");continue}if(H.autoUpdate===!1&&H.needsUpdate===!1)continue;s.copy(H.mapSize);const J=H.getFrameExtents();s.multiply(J),r.copy(H.mapSize),(s.x>h||s.y>h)&&(s.x>h&&(r.x=Math.floor(h/J.x),s.x=r.x*J.x,H.mapSize.x=r.x),s.y>h&&(r.y=Math.floor(h/J.y),s.y=r.y*J.y,H.mapSize.y=r.y));const G=i.state.buffers.depth.getReversed();if(H.camera._reversedDepth=G,H.map===null||I===!0){if(H.map!==null&&(H.map.depthTexture!==null&&(H.map.depthTexture.dispose(),H.map.depthTexture=null),H.map.dispose()),this.type===ua){if(B.isPointLight){Ge("WebGLShadowMap: VSM shadow maps are not supported for PointLights. Use PCF or BasicShadowMap instead.");continue}H.map=new yn(s.x,s.y,{format:ks,type:$t,minFilter:Bt,magFilter:Bt,generateMipmaps:!1}),H.map.texture.name=B.name+".shadowMap",H.map.depthTexture=new zs(s.x,s.y,An),H.map.depthTexture.name=B.name+".shadowMapDepth",H.map.depthTexture.format=us,H.map.depthTexture.compareFunction=null,H.map.depthTexture.minFilter=zt,H.map.depthTexture.magFilter=zt}else B.isPointLight?(H.map=new od(s.x),H.map.depthTexture=new d0(s.x,wi)):(H.map=new yn(s.x,s.y),H.map.depthTexture=new zs(s.x,s.y,wi)),H.map.depthTexture.name=B.name+".shadowMap",H.map.depthTexture.format=us,this.type===Ma?(H.map.depthTexture.compareFunction=G?Km:jm,H.map.depthTexture.minFilter=Bt,H.map.depthTexture.magFilter=Bt):(H.map.depthTexture.compareFunction=null,H.map.depthTexture.minFilter=zt,H.map.depthTexture.magFilter=zt);H.camera.updateProjectionMatrix()}H.map.isWebGLCubeRenderTarget!==!0&&(H.map.width!==s.x||H.map.height!==s.y)&&H.map.setSize(s.x,s.y);const j=H.map.isWebGLCubeRenderTarget?6:H.getViewportCount();B.isPointLight!==!0&&H.updateMatrices(B,S);const Y=(H.camera.layers.mask&4294967294)!==0?H.camera.layers:S.layers;for(let pe=0;pe<j;pe++){const he=H.getCamera(pe);if(B.isPointLight){const V=H.camera,ce=H.matrix,Me=B.distance||V.far;Me!==V.far&&(V.far=Me,V.updateProjectionMatrix()),sa.setFromMatrixPosition(B.matrixWorld),V.position.copy(sa),Gc.copy(V.position),Gc.add(NM[pe]),V.up.copy(IM[pe]),V.lookAt(Gc),V.updateMatrixWorld(),ce.makeTranslation(-sa.x,-sa.y,-sa.z),_p.multiplyMatrices(V.projectionMatrix,V.matrixWorldInverse),H._frustum.setFromProjectionMatrix(_p,V.coordinateSystem,V.reversedDepth)}if(H.map.isWebGLCubeRenderTarget)i.setRenderTarget(H.map,pe),i.clear();else{pe===0&&(i.setRenderTarget(H.map),i.clear());const V=H.getViewport(pe);a.set(r.x*V.x,r.y*V.y,r.x*V.z,r.y*V.w),N.viewport(a)}n=H.getFrustum(pe),v(_,S,he,B,Y,this.type)}H.isPointLightShadow!==!0&&this.type===ua&&x(H,S),H.needsUpdate=!1}p=this.type,g.needsUpdate=!1,i.setRenderTarget(L,A,R)};function x(w,_){const S=e.update(b);d.defines.VSM_SAMPLES!==w.blurSamples&&(d.defines.VSM_SAMPLES=w.blurSamples,f.defines.VSM_SAMPLES=w.blurSamples,d.needsUpdate=!0,f.needsUpdate=!0),w.mapPass===null?w.mapPass=new yn(s.x,s.y,{format:ks,type:$t}):(w.mapPass.width!==w.map.width||w.mapPass.height!==w.map.height)&&w.mapPass.setSize(w.map.width,w.map.height),d.uniforms.shadow_pass.value=w.map.depthTexture,d.uniforms.resolution.value.set(w.map.width,w.map.height),d.uniforms.radius.value=w.radius,i.setRenderTarget(w.mapPass),i.clear(),i.renderBufferDirect(_,null,S,d,b,null),f.uniforms.shadow_pass.value=w.mapPass.texture,f.uniforms.resolution.value.set(w.map.width,w.map.height),f.uniforms.radius.value=w.radius,i.setRenderTarget(w.map),i.clear(),i.renderBufferDirect(_,null,S,f,b,null)}function y(w,_,S,L){let A=null;const R=S.isPointLight===!0?w.customDistanceMaterial:w.customDepthMaterial;if(R!==void 0)A=R;else if(A=S.isPointLight===!0?l:o,i.localClippingEnabled&&_.clipShadows===!0&&Array.isArray(_.clippingPlanes)&&_.clippingPlanes.length!==0||_.displacementMap&&_.displacementScale!==0||_.alphaMap&&_.alphaTest>0||_.map&&_.alphaTest>0||_.alphaToCoverage===!0){const N=A.uuid,I=_.uuid;let C=c[N];C===void 0&&(C={},c[N]=C);let U=C[I];U===void 0&&(U=A.clone(),C[I]=U,_.addEventListener("dispose",M)),A=U}if(A.visible=_.visible,A.wireframe=_.wireframe,L===ua?A.side=_.shadowSide!==null?_.shadowSide:_.side:A.side=_.shadowSide!==null?_.shadowSide:u[_.side],A.alphaMap=_.alphaMap,A.alphaTest=_.alphaToCoverage===!0?.5:_.alphaTest,A.map=_.map,A.clipShadows=_.clipShadows,A.clippingPlanes=_.clippingPlanes,A.clipIntersection=_.clipIntersection,A.displacementMap=_.displacementMap,A.displacementScale=_.displacementScale,A.displacementBias=_.displacementBias,A.wireframeLinewidth=_.wireframeLinewidth,A.linewidth=_.linewidth,S.isPointLight===!0&&A.isMeshDistanceMaterial===!0){const N=i.properties.get(A);N.light=S}return A}function v(w,_,S,L,A,R){if(w.visible===!1)return;if(w.layers.test(A)&&(w.isMesh||w.isLine||w.isPoints)&&(w.castShadow||w.receiveShadow&&R===ua)&&(!w.frustumCulled||w.intersectsFrustum(n))){w.modelViewMatrix.multiplyMatrices(S.matrixWorldInverse,w.matrixWorld);const C=e.update(w),U=w.material;if(Array.isArray(U)){const B=C.groups;for(let H=0,J=B.length;H<J;H++){const G=B[H],j=U[G.materialIndex];if(j&&j.visible){const Y=y(w,j,L,R);w.onBeforeShadow(i,w,_,S,C,Y,G),i.renderBufferDirect(S,null,C,Y,w,G),w.onAfterShadow(i,w,_,S,C,Y,G)}}}else if(U.visible){const B=y(w,U,L,R);w.onBeforeShadow(i,w,_,S,C,B,null),i.renderBufferDirect(S,null,C,B,w,null),w.onAfterShadow(i,w,_,S,C,B,null)}}const I=w.children;for(let C=0,U=I.length;C<U;C++)v(I[C],_,S,L,A,R)}function M(w){w.target.removeEventListener("dispose",M);for(const S in c){const L=c[S],A=w.target.uuid;A in L&&(L[A].dispose(),delete L[A])}}}function UM(i,e){function t(){let F=!1;const ne=new Lt;let Q=null;const Te=new Lt(0,0,0,0);return{setMask:function(xe){Q!==xe&&!F&&(i.colorMask(xe,xe,xe,xe),Q=xe)},setLocked:function(xe){F=xe},setClear:function(xe,we,Ve,rt,ge){ge===!0&&(xe*=rt,we*=rt,Ve*=rt),ne.set(xe,we,Ve,rt),Te.equals(ne)===!1&&(i.clearColor(xe,we,Ve,rt),Te.copy(ne))},reset:function(){F=!1,Q=null,Te.set(-1,0,0,0)}}}function n(){let F=!1,ne=!1,Q=null,Te=null,xe=null;return{setReversed:function(we){if(ne!==we){const Ve=e.get("EXT_clip_control");we?Ve.clipControlEXT(Ve.LOWER_LEFT_EXT,Ve.ZERO_TO_ONE_EXT):Ve.clipControlEXT(Ve.LOWER_LEFT_EXT,Ve.NEGATIVE_ONE_TO_ONE_EXT),ne=we;const rt=xe;xe=null,this.setClear(rt)}},getReversed:function(){return ne},setTest:function(we){we?de(i.DEPTH_TEST):me(i.DEPTH_TEST)},setMask:function(we){Q!==we&&!F&&(i.depthMask(we),Q=we)},setFunc:function(we){if(ne&&(we=Gb[we]),Te!==we){switch(we){case vh:i.depthFunc(i.NEVER);break;case _h:i.depthFunc(i.ALWAYS);break;case xh:i.depthFunc(i.LESS);break;case Fa:i.depthFunc(i.LEQUAL);break;case yh:i.depthFunc(i.EQUAL);break;case Sh:i.depthFunc(i.GEQUAL);break;case Mh:i.depthFunc(i.GREATER);break;case wh:i.depthFunc(i.NOTEQUAL);break;default:i.depthFunc(i.LEQUAL)}Te=we}},setLocked:function(we){F=we},setClear:function(we){xe!==we&&(xe=we,ne&&(we=1-we),i.clearDepth(we))},reset:function(){F=!1,Q=null,Te=null,xe=null,ne=!1}}}function s(){let F=!1,ne=null,Q=null,Te=null,xe=null,we=null,Ve=null,rt=null,ge=null;return{setTest:function(qe){F||(qe?de(i.STENCIL_TEST):me(i.STENCIL_TEST))},setMask:function(qe){ne!==qe&&!F&&(i.stencilMask(qe),ne=qe)},setFunc:function(qe,st,Ce){(Q!==qe||Te!==st||xe!==Ce)&&(i.stencilFunc(qe,st,Ce),Q=qe,Te=st,xe=Ce)},setOp:function(qe,st,Ce){(we!==qe||Ve!==st||rt!==Ce)&&(i.stencilOp(qe,st,Ce),we=qe,Ve=st,rt=Ce)},setLocked:function(qe){F=qe},setClear:function(qe){ge!==qe&&(i.clearStencil(qe),ge=qe)},reset:function(){F=!1,ne=null,Q=null,Te=null,xe=null,we=null,Ve=null,rt=null,ge=null}}}const r=new t,a=new n,o=new s;let l={};const c=new WeakMap;let h={},u={},d={},f=new WeakMap,m=[],b=null,g=!1,p=null,x=null,y=null,v=null,M=null,w=null,_=null,S=new Be(0,0,0),L=0,A=!1,R=null,N=null,I=null,C=null,U=null;const B=i.getParameter(i.MAX_COMBINED_TEXTURE_IMAGE_UNITS);let H=!1,J=0;const G=i.getParameter(i.VERSION);G.indexOf("WebGL")!==-1?(J=parseFloat(/^WebGL (\d)/.exec(G)[1]),H=J>=1):G.indexOf("OpenGL ES")!==-1&&(J=parseFloat(/^OpenGL ES (\d)/.exec(G)[1]),H=J>=2);let j=null,Y={};const pe=i.getParameter(i.SCISSOR_BOX),he=i.getParameter(i.VIEWPORT),V=new Lt().fromArray(pe),ce=new Lt().fromArray(he);function Me(F,ne,Q,Te){const xe=new Uint8Array(4),we=i.createTexture();i.bindTexture(F,we),i.texParameteri(F,i.TEXTURE_MIN_FILTER,i.NEAREST),i.texParameteri(F,i.TEXTURE_MAG_FILTER,i.NEAREST);for(let Ve=0;Ve<Q;Ve++)F===i.TEXTURE_3D||F===i.TEXTURE_2D_ARRAY?i.texImage3D(ne,0,i.RGBA,1,1,Te,0,i.RGBA,i.UNSIGNED_BYTE,xe):i.texImage2D(ne+Ve,0,i.RGBA,1,1,0,i.RGBA,i.UNSIGNED_BYTE,xe);return we}const Re={};Re[i.TEXTURE_2D]=Me(i.TEXTURE_2D,i.TEXTURE_2D,1),Re[i.TEXTURE_CUBE_MAP]=Me(i.TEXTURE_CUBE_MAP,i.TEXTURE_CUBE_MAP_POSITIVE_X,6),Re[i.TEXTURE_2D_ARRAY]=Me(i.TEXTURE_2D_ARRAY,i.TEXTURE_2D_ARRAY,1,1),Re[i.TEXTURE_3D]=Me(i.TEXTURE_3D,i.TEXTURE_3D,1,1),r.setClear(0,0,0,1),a.setClear(1),o.setClear(0),de(i.DEPTH_TEST),a.setFunc(Fa),_e(!1),ue(Wd),de(i.CULL_FACE),ae(wn);function de(F){h[F]!==!0&&(i.enable(F),h[F]=!0)}function me(F){h[F]!==!1&&(i.disable(F),h[F]=!1)}function te(F,ne){return d[F]!==ne?(i.bindFramebuffer(F,ne),d[F]=ne,F===i.DRAW_FRAMEBUFFER&&(d[i.FRAMEBUFFER]=ne),F===i.FRAMEBUFFER&&(d[i.DRAW_FRAMEBUFFER]=ne),!0):!1}function se(F,ne){let Q=m,Te=!1;if(F){Q=f.get(ne),Q===void 0&&(Q=[],f.set(ne,Q));const xe=F.textures;if(Q.length!==xe.length||Q[0]!==i.COLOR_ATTACHMENT0){for(let we=0,Ve=xe.length;we<Ve;we++)Q[we]=i.COLOR_ATTACHMENT0+we;Q.length=xe.length,Te=!0}}else Q[0]!==i.BACK&&(Q[0]=i.BACK,Te=!0);Te&&i.drawBuffers(Q)}function le(F){return b!==F?(i.useProgram(F),b=F,!0):!1}const De={[xi]:i.FUNC_ADD,[hb]:i.FUNC_SUBTRACT,[ub]:i.FUNC_REVERSE_SUBTRACT};De[db]=i.MIN,De[fb]=i.MAX;const $={[da]:i.ZERO,[pb]:i.ONE,[mb]:i.SRC_COLOR,[Pm]:i.SRC_ALPHA,[_b]:i.SRC_ALPHA_SATURATE,[bh]:i.DST_COLOR,[gh]:i.DST_ALPHA,[gb]:i.ONE_MINUS_SRC_COLOR,[Lm]:i.ONE_MINUS_SRC_ALPHA,[vb]:i.ONE_MINUS_DST_COLOR,[bb]:i.ONE_MINUS_DST_ALPHA,[xb]:i.CONSTANT_COLOR,[yb]:i.ONE_MINUS_CONSTANT_COLOR,[Sb]:i.CONSTANT_ALPHA,[Mb]:i.ONE_MINUS_CONSTANT_ALPHA};function ae(F,ne,Q,Te,xe,we,Ve,rt,ge,qe){if(F===wn){g===!0&&(me(i.BLEND),g=!1);return}if(g===!1&&(de(i.BLEND),g=!0),F!==Cm){if(F!==p||qe!==A){if((x!==xi||M!==xi)&&(i.blendEquation(i.FUNC_ADD),x=xi,M=xi),qe)switch(F){case wa:i.blendFuncSeparate(i.ONE,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case Ia:i.blendFunc(i.ONE,i.ONE);break;case qd:i.blendFuncSeparate(i.ZERO,i.ONE_MINUS_SRC_COLOR,i.ZERO,i.ONE);break;case Xd:i.blendFuncSeparate(i.DST_COLOR,i.ONE_MINUS_SRC_ALPHA,i.ZERO,i.ONE);break;default:Ke("WebGLState: Invalid blending: ",F);break}else switch(F){case wa:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case Ia:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE,i.ONE,i.ONE);break;case qd:Ke("WebGLState: SubtractiveBlending requires material.premultipliedAlpha = true");break;case Xd:Ke("WebGLState: MultiplyBlending requires material.premultipliedAlpha = true");break;default:Ke("WebGLState: Invalid blending: ",F);break}y=null,v=null,w=null,_=null,S.set(0,0,0),L=0,p=F,A=qe}return}xe=xe||ne,we=we||Q,Ve=Ve||Te,(ne!==x||xe!==M)&&(i.blendEquationSeparate(De[ne],De[xe]),x=ne,M=xe),(Q!==y||Te!==v||we!==w||Ve!==_)&&(i.blendFuncSeparate($[Q],$[Te],$[we],$[Ve]),y=Q,v=Te,w=we,_=Ve),(rt.equals(S)===!1||ge!==L)&&(i.blendColor(rt.r,rt.g,rt.b,ge),S.copy(rt),L=ge),p=F,A=!1}function oe(F,ne){F.side===Un?me(i.CULL_FACE):de(i.CULL_FACE);let Q=F.side===mn;ne&&(Q=!Q),_e(Q),F.blending===wa&&F.transparent===!1?ae(wn):ae(F.blending,F.blendEquation,F.blendSrc,F.blendDst,F.blendEquationAlpha,F.blendSrcAlpha,F.blendDstAlpha,F.blendColor,F.blendAlpha,F.premultipliedAlpha),a.setFunc(F.depthFunc),a.setTest(F.depthTest),a.setMask(F.depthWrite),r.setMask(F.colorWrite);const Te=F.stencilWrite;o.setTest(Te),Te&&(o.setMask(F.stencilWriteMask),o.setFunc(F.stencilFunc,F.stencilRef,F.stencilFuncMask),o.setOp(F.stencilFail,F.stencilZFail,F.stencilZPass)),Ie(F.polygonOffset,F.polygonOffsetFactor,F.polygonOffsetUnits),F.alphaToCoverage===!0?de(i.SAMPLE_ALPHA_TO_COVERAGE):me(i.SAMPLE_ALPHA_TO_COVERAGE)}function _e(F){R!==F&&(F?i.frontFace(i.CW):i.frontFace(i.CCW),R=F)}function ue(F){F!==ob?(de(i.CULL_FACE),F!==N&&(F===Wd?i.cullFace(i.BACK):F===lb?i.cullFace(i.FRONT):i.cullFace(i.FRONT_AND_BACK))):me(i.CULL_FACE),N=F}function je(F){F!==I&&(H&&i.lineWidth(F),I=F)}function Ie(F,ne,Q){F?(de(i.POLYGON_OFFSET_FILL),(C!==ne||U!==Q)&&(C=ne,U=Q,a.getReversed()&&(ne=-ne,Q=-Q),i.polygonOffset(ne,Q))):me(i.POLYGON_OFFSET_FILL)}function Ze(F){F?de(i.SCISSOR_TEST):me(i.SCISSOR_TEST)}function tt(F){F===void 0&&(F=i.TEXTURE0+B-1),j!==F&&(i.activeTexture(F),j=F)}function lt(F,ne,Q){Q===void 0&&(j===null?Q=i.TEXTURE0+B-1:Q=j);let Te=Y[Q];Te===void 0&&(Te={type:void 0,texture:void 0},Y[Q]=Te),(Te.type!==F||Te.texture!==ne)&&(j!==Q&&(i.activeTexture(Q),j=Q),i.bindTexture(F,ne||Re[F]),Te.type=F,Te.texture=ne)}function O(){const F=Y[j];F!==void 0&&F.type!==void 0&&(i.bindTexture(F.type,null),F.type=void 0,F.texture=void 0)}function mt(){try{i.compressedTexImage2D(...arguments)}catch(F){Ke("WebGLState:",F)}}function Je(){try{i.compressedTexImage3D(...arguments)}catch(F){Ke("WebGLState:",F)}}function gt(){try{i.texSubImage2D(...arguments)}catch(F){Ke("WebGLState:",F)}}function ye(){try{i.texSubImage3D(...arguments)}catch(F){Ke("WebGLState:",F)}}function At(){try{i.compressedTexSubImage2D(...arguments)}catch(F){Ke("WebGLState:",F)}}function ze(){try{i.compressedTexSubImage3D(...arguments)}catch(F){Ke("WebGLState:",F)}}function Xe(){try{i.texStorage2D(...arguments)}catch(F){Ke("WebGLState:",F)}}function P(){try{i.texStorage3D(...arguments)}catch(F){Ke("WebGLState:",F)}}function T(){try{i.texImage2D(...arguments)}catch(F){Ke("WebGLState:",F)}}function W(){try{i.texImage3D(...arguments)}catch(F){Ke("WebGLState:",F)}}function fe(F){return u[F]!==void 0?u[F]:i.getParameter(F)}function ie(F,ne){u[F]!==ne&&(i.pixelStorei(F,ne),u[F]=ne)}function be(F){V.equals(F)===!1&&(i.scissor(F.x,F.y,F.z,F.w),V.copy(F))}function Se(F){ce.equals(F)===!1&&(i.viewport(F.x,F.y,F.z,F.w),ce.copy(F))}function Z(F,ne){let Q=c.get(ne);Q===void 0&&(Q=new WeakMap,c.set(ne,Q));let Te=Q.get(F);Te===void 0&&(Te=i.getUniformBlockIndex(ne,F.name),i.uniformBlockBinding(ne,Te,Te),Q.set(F,Te))}function ee(F,ne,Q){const xe=c.get(ne).get(F);l[xe]!==Q&&(i.bindBufferBase(i.UNIFORM_BUFFER,xe,Q),l[xe]=Q)}function ve(){i.disable(i.BLEND),i.disable(i.CULL_FACE),i.disable(i.DEPTH_TEST),i.disable(i.POLYGON_OFFSET_FILL),i.disable(i.SCISSOR_TEST),i.disable(i.STENCIL_TEST),i.disable(i.SAMPLE_ALPHA_TO_COVERAGE),i.blendEquation(i.FUNC_ADD),i.blendFunc(i.ONE,i.ZERO),i.blendFuncSeparate(i.ONE,i.ZERO,i.ONE,i.ZERO),i.blendColor(0,0,0,0),i.colorMask(!0,!0,!0,!0),i.clearColor(0,0,0,0),i.depthMask(!0),i.depthFunc(i.LESS),a.setReversed(!1),i.clearDepth(1),i.stencilMask(4294967295),i.stencilFunc(i.ALWAYS,0,4294967295),i.stencilOp(i.KEEP,i.KEEP,i.KEEP),i.clearStencil(0),i.cullFace(i.BACK),i.frontFace(i.CCW),i.polygonOffset(0,0),i.activeTexture(i.TEXTURE0),i.bindFramebuffer(i.FRAMEBUFFER,null),i.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),i.bindFramebuffer(i.READ_FRAMEBUFFER,null),i.useProgram(null),i.lineWidth(1),i.scissor(0,0,i.canvas.width,i.canvas.height),i.viewport(0,0,i.canvas.width,i.canvas.height),i.pixelStorei(i.PACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,!1),i.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),i.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,i.BROWSER_DEFAULT_WEBGL),i.pixelStorei(i.PACK_ROW_LENGTH,0),i.pixelStorei(i.PACK_SKIP_PIXELS,0),i.pixelStorei(i.PACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_ROW_LENGTH,0),i.pixelStorei(i.UNPACK_IMAGE_HEIGHT,0),i.pixelStorei(i.UNPACK_SKIP_PIXELS,0),i.pixelStorei(i.UNPACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_SKIP_IMAGES,0),h={},u={},j=null,Y={},d={},l={},f=new WeakMap,m=[],b=null,g=!1,p=null,x=null,y=null,v=null,M=null,w=null,_=null,S=new Be(0,0,0),L=0,A=!1,R=null,N=null,I=null,C=null,U=null,V.set(0,0,i.canvas.width,i.canvas.height),ce.set(0,0,i.canvas.width,i.canvas.height),r.reset(),a.reset(),o.reset()}return{buffers:{color:r,depth:a,stencil:o},enable:de,disable:me,bindFramebuffer:te,drawBuffers:se,useProgram:le,setBlending:ae,setMaterial:oe,setFlipSided:_e,setCullFace:ue,setLineWidth:je,setPolygonOffset:Ie,setScissorTest:Ze,activeTexture:tt,bindTexture:lt,unbindTexture:O,compressedTexImage2D:mt,compressedTexImage3D:Je,texImage2D:T,texImage3D:W,pixelStorei:ie,getParameter:fe,updateUBOMapping:Z,uniformBlockBinding:ee,texStorage2D:Xe,texStorage3D:P,texSubImage2D:gt,texSubImage3D:ye,compressedTexSubImage2D:At,compressedTexSubImage3D:ze,scissor:be,viewport:Se,reset:ve}}function OM(i,e,t,n,s,r,a){const o=e.has("WEBGL_multisampled_render_to_texture")?e.get("WEBGL_multisampled_render_to_texture"):null,l=typeof navigator>"u"?!1:/OculusBrowser/g.test(navigator.userAgent),c=new re,h=new WeakMap,u=new Set;let d;const f=new WeakMap,m=new Set,b=new FinalizationRegistry(P=>m.delete(P));let g=!1;try{g=typeof OffscreenCanvas<"u"&&new OffscreenCanvas(1,1).getContext("2d")!==null}catch{}function p(P,T){return g?new OffscreenCanvas(P,T):Va("canvas")}function x(P,T,W){let fe=1;const ie=Xe(P);if((ie.width>W||ie.height>W)&&(fe=W/Math.max(ie.width,ie.height)),fe<1)if(typeof HTMLImageElement<"u"&&P instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&P instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&P instanceof ImageBitmap||typeof VideoFrame<"u"&&P instanceof VideoFrame){const be=Math.floor(fe*ie.width),Se=Math.floor(fe*ie.height);d===void 0&&(d=p(be,Se));const Z=T?p(be,Se):d;return Z.width=be,Z.height=Se,Z.getContext("2d").drawImage(P,0,0,be,Se),Ge("WebGLRenderer: Texture has been resized from ("+ie.width+"x"+ie.height+") to ("+be+"x"+Se+")."),Z}else return"data"in P&&Ge("WebGLRenderer: Image in DataTexture is too big ("+ie.width+"x"+ie.height+")."),P;return P}function y(P){return P.generateMipmaps}function v(P){i.generateMipmap(P)}function M(P){return P.isWebGLCubeRenderTarget?i.TEXTURE_CUBE_MAP:P.isWebGL3DRenderTarget?i.TEXTURE_3D:P.isWebGLArrayRenderTarget||P.isCompressedArrayTexture?i.TEXTURE_2D_ARRAY:i.TEXTURE_2D}function w(P,T,W,fe,ie,be=!1){if(P!==null){if(i[P]!==void 0)return i[P];Ge("WebGLRenderer: Attempt to use non-existing WebGL internal format '"+P+"'")}let Se;fe&&(Se=e.get("EXT_texture_norm16"),Se||Ge("WebGLRenderer: Unable to use normalized textures without EXT_texture_norm16 extension"));let Z=T;if(T===i.RED&&(W===i.FLOAT&&(Z=i.R32F),W===i.HALF_FLOAT&&(Z=i.R16F),W===i.UNSIGNED_BYTE&&(Z=i.R8),W===i.UNSIGNED_SHORT&&Se&&(Z=Se.R16_EXT),W===i.SHORT&&Se&&(Z=Se.R16_SNORM_EXT)),T===i.RED_INTEGER&&(W===i.UNSIGNED_BYTE&&(Z=i.R8UI),W===i.UNSIGNED_SHORT&&(Z=i.R16UI),W===i.UNSIGNED_INT&&(Z=i.R32UI),W===i.BYTE&&(Z=i.R8I),W===i.SHORT&&(Z=i.R16I),W===i.INT&&(Z=i.R32I)),T===i.RG&&(W===i.FLOAT&&(Z=i.RG32F),W===i.HALF_FLOAT&&(Z=i.RG16F),W===i.UNSIGNED_BYTE&&(Z=i.RG8),W===i.UNSIGNED_SHORT&&Se&&(Z=Se.RG16_EXT),W===i.SHORT&&Se&&(Z=Se.RG16_SNORM_EXT)),T===i.RG_INTEGER&&(W===i.UNSIGNED_BYTE&&(Z=i.RG8UI),W===i.UNSIGNED_SHORT&&(Z=i.RG16UI),W===i.UNSIGNED_INT&&(Z=i.RG32UI),W===i.BYTE&&(Z=i.RG8I),W===i.SHORT&&(Z=i.RG16I),W===i.INT&&(Z=i.RG32I)),T===i.RGB_INTEGER&&(W===i.UNSIGNED_BYTE&&(Z=i.RGB8UI),W===i.UNSIGNED_SHORT&&(Z=i.RGB16UI),W===i.UNSIGNED_INT&&(Z=i.RGB32UI),W===i.BYTE&&(Z=i.RGB8I),W===i.SHORT&&(Z=i.RGB16I),W===i.INT&&(Z=i.RGB32I)),T===i.RGBA_INTEGER&&(W===i.UNSIGNED_BYTE&&(Z=i.RGBA8UI),W===i.UNSIGNED_SHORT&&(Z=i.RGBA16UI),W===i.UNSIGNED_INT&&(Z=i.RGBA32UI),W===i.BYTE&&(Z=i.RGBA8I),W===i.SHORT&&(Z=i.RGBA16I),W===i.INT&&(Z=i.RGBA32I)),T===i.RGB&&(W===i.UNSIGNED_SHORT&&Se&&(Z=Se.RGB16_EXT),W===i.SHORT&&Se&&(Z=Se.RGB16_SNORM_EXT),W===i.UNSIGNED_INT_5_9_9_9_REV&&(Z=i.RGB9_E5),W===i.UNSIGNED_INT_10F_11F_11F_REV&&(Z=i.R11F_G11F_B10F)),T===i.RGBA){const ee=be?Ml:ut.getTransfer(ie);W===i.FLOAT&&(Z=i.RGBA32F),W===i.HALF_FLOAT&&(Z=i.RGBA16F),W===i.UNSIGNED_BYTE&&(Z=ee===Tt?i.SRGB8_ALPHA8:i.RGBA8),W===i.UNSIGNED_SHORT&&Se&&(Z=Se.RGBA16_EXT),W===i.SHORT&&Se&&(Z=Se.RGBA16_SNORM_EXT),W===i.UNSIGNED_SHORT_4_4_4_4&&(Z=i.RGBA4),W===i.UNSIGNED_SHORT_5_5_5_1&&(Z=i.RGB5_A1)}return(Z===i.R16F||Z===i.R32F||Z===i.RG16F||Z===i.RG32F||Z===i.RGBA16F||Z===i.RGBA32F)&&e.get("EXT_color_buffer_float"),Z}function _(P,T){let W;return P?T===null||T===wi||T===Os?W=i.DEPTH24_STENCIL8:T===An?W=i.DEPTH32F_STENCIL8:T===Ba&&(W=i.DEPTH24_STENCIL8,Ge("DepthTexture: 16 bit depth attachment is not supported with stencil. Using 24-bit attachment.")):T===null||T===wi||T===Os?W=i.DEPTH_COMPONENT24:T===An?W=i.DEPTH_COMPONENT32F:T===Ba&&(W=i.DEPTH_COMPONENT16),W}function S(P,T){return y(P)===!0||P.isFramebufferTexture&&P.minFilter!==zt&&P.minFilter!==Bt?Math.log2(Math.max(T.width,T.height))+1:P.mipmaps.length>0?P.mipmaps.length:P.isCompressedTexture&&Array.isArray(P.image)?T.mipmaps.length:1}function L(P){const T=new WeakRef(P);n.get(P).__ref=T,m.add(T),b.register(P,T,T)}function A(P){const T=n.get(P).__ref;T!==void 0&&(m.delete(T),b.unregister(T))}function R(P){I(P.target)}function N(P){C(P.target)}function I(P){P.removeEventListener("dispose",R),A(P),B(P),P.isVideoTexture&&h.delete(P),P.isHTMLTexture&&u.delete(P)}function C(P){P.removeEventListener("dispose",N),A(P),J(P)}function U(){for(const P of m){const T=P.deref();T!==void 0&&(T.isRenderTarget===!0?C(T):I(T))}m.clear(),u.clear()}function B(P){const T=n.get(P);if(T.__webglInit===void 0)return;const W=P.source,fe=f.get(W);if(fe){const ie=fe[T.__cacheKey];ie.usedTimes--,ie.usedTimes===0&&H(P),Object.keys(fe).length===0&&f.delete(W)}n.remove(P)}function H(P){const T=n.get(P);i.deleteTexture(T.__webglTexture);const W=P.source,fe=f.get(W);delete fe[T.__cacheKey],a.memory.textures--}function J(P){const T=n.get(P);T.__depthDisposeCallback&&T.__depthDisposeCallback();const W=P.depthTexture;if(W&&W.renderTarget===P&&I(W),P.isWebGLCubeRenderTarget)for(let ie=0;ie<6;ie++){if(Array.isArray(T.__webglFramebuffer[ie]))for(let be=0;be<T.__webglFramebuffer[ie].length;be++)i.deleteFramebuffer(T.__webglFramebuffer[ie][be]);else i.deleteFramebuffer(T.__webglFramebuffer[ie]);T.__webglDepthbuffer&&i.deleteRenderbuffer(T.__webglDepthbuffer[ie])}else{if(Array.isArray(T.__webglFramebuffer))for(let ie=0;ie<T.__webglFramebuffer.length;ie++)i.deleteFramebuffer(T.__webglFramebuffer[ie]);else i.deleteFramebuffer(T.__webglFramebuffer);if(T.__webglDepthbuffer&&i.deleteRenderbuffer(T.__webglDepthbuffer),T.__webglMultisampledFramebuffer&&i.deleteFramebuffer(T.__webglMultisampledFramebuffer),T.__webglColorRenderbuffer)for(let ie=0;ie<T.__webglColorRenderbuffer.length;ie++)T.__webglColorRenderbuffer[ie]&&i.deleteRenderbuffer(T.__webglColorRenderbuffer[ie]);T.__webglDepthRenderbuffer&&i.deleteRenderbuffer(T.__webglDepthRenderbuffer)}const fe=P.textures;for(let ie=0,be=fe.length;ie<be;ie++){const Se=n.get(fe[ie]);Se.__webglTexture&&(i.deleteTexture(Se.__webglTexture),a.memory.textures--),n.remove(fe[ie])}n.remove(P)}let G=0;function j(){G=0}function Y(){return G}function pe(P){G=P}function he(){const P=G;return P>=s.maxTextures&&Ge("WebGLTextures: Trying to use "+(P+1)+" texture units while this GPU supports only "+s.maxTextures),G+=1,P}function V(P){const T=[];return T.push(P.wrapS),T.push(P.wrapT),T.push(P.wrapR||0),T.push(P.magFilter),T.push(P.minFilter),T.push(P.anisotropy),T.push(P.internalFormat),T.push(P.format),T.push(P.type),T.push(P.generateMipmaps),T.push(P.mipmapsAutoUpdate),T.push(P.premultiplyAlpha),T.push(P.flipY),T.push(P.unpackAlignment),T.push(P.colorSpace),T.join()}function ce(P,T){const W=n.get(P);if(P.isVideoTexture&&At(P),P.isRenderTargetTexture===!1&&P.isExternalTexture!==!0&&P.version>0&&W.__version!==P.version){const fe=P.image;if(fe===null)Ge("WebGLRenderer: Texture marked for update but no image data found.");else if(fe.complete===!1)Ge("WebGLRenderer: Texture marked for update but image is incomplete");else{oe(W,P,T);return}}else P.isExternalTexture&&(W.__webglTexture=P.sourceTexture?P.sourceTexture:null);t.bindTexture(i.TEXTURE_2D,W.__webglTexture,i.TEXTURE0+T)}function Me(P,T){const W=n.get(P);if(P.isRenderTargetTexture===!1&&P.version>0&&W.__version!==P.version){oe(W,P,T);return}else P.isExternalTexture&&(W.__webglTexture=P.sourceTexture?P.sourceTexture:null);t.bindTexture(i.TEXTURE_2D_ARRAY,W.__webglTexture,i.TEXTURE0+T)}function Re(P,T){const W=n.get(P);if(P.isRenderTargetTexture===!1&&P.version>0&&W.__version!==P.version){oe(W,P,T);return}t.bindTexture(i.TEXTURE_3D,W.__webglTexture,i.TEXTURE0+T)}function de(P,T){const W=n.get(P);if(P.version>0&&W.__version!==P.version){_e(W,P,T);return}t.bindTexture(i.TEXTURE_CUBE_MAP,W.__webglTexture,i.TEXTURE0+T)}const me={[Zn]:i.REPEAT,[On]:i.CLAMP_TO_EDGE,[ka]:i.MIRRORED_REPEAT},te={[zt]:i.NEAREST,[Bm]:i.NEAREST_MIPMAP_NEAREST,[fa]:i.NEAREST_MIPMAP_LINEAR,[Bt]:i.LINEAR,[sl]:i.LINEAR_MIPMAP_NEAREST,[ri]:i.LINEAR_MIPMAP_LINEAR},se={[Db]:i.NEVER,[$m]:i.ALWAYS,[Nb]:i.LESS,[jm]:i.LEQUAL,[Ib]:i.EQUAL,[Km]:i.GEQUAL,[Fb]:i.GREATER,[Ub]:i.NOTEQUAL};function le(P,T){if(T.type===An&&e.has("OES_texture_float_linear")===!1&&(T.magFilter===Bt||T.magFilter===sl||T.magFilter===fa||T.magFilter===ri||T.minFilter===Bt||T.minFilter===sl||T.minFilter===fa||T.minFilter===ri)&&Ge("WebGLRenderer: Unable to use linear filtering with floating point textures. OES_texture_float_linear not supported on this device."),i.texParameteri(P,i.TEXTURE_WRAP_S,me[T.wrapS]),i.texParameteri(P,i.TEXTURE_WRAP_T,me[T.wrapT]),(P===i.TEXTURE_3D||P===i.TEXTURE_2D_ARRAY)&&i.texParameteri(P,i.TEXTURE_WRAP_R,me[T.wrapR]),i.texParameteri(P,i.TEXTURE_MAG_FILTER,te[T.magFilter]),i.texParameteri(P,i.TEXTURE_MIN_FILTER,te[T.minFilter]),T.compareFunction&&(i.texParameteri(P,i.TEXTURE_COMPARE_MODE,i.COMPARE_REF_TO_TEXTURE),i.texParameteri(P,i.TEXTURE_COMPARE_FUNC,se[T.compareFunction])),e.has("EXT_texture_filter_anisotropic")===!0){if(T.magFilter===zt||T.minFilter!==fa&&T.minFilter!==ri||T.type===An&&e.has("OES_texture_float_linear")===!1)return;if(T.anisotropy>1||n.get(T).__currentAnisotropy){const W=e.get("EXT_texture_filter_anisotropic");i.texParameterf(P,W.TEXTURE_MAX_ANISOTROPY_EXT,Math.min(T.anisotropy,s.getMaxAnisotropy())),n.get(T).__currentAnisotropy=T.anisotropy}}}function De(P,T){let W=!1;P.__webglInit===void 0&&(P.__webglInit=!0,T.addEventListener("dispose",R),L(T));const fe=T.source;let ie=f.get(fe);ie===void 0&&(ie={},f.set(fe,ie));const be=V(T);if(be!==P.__cacheKey){ie[be]===void 0&&(ie[be]={texture:i.createTexture(),usedTimes:0},a.memory.textures++,W=!0),ie[be].usedTimes++;const Se=ie[P.__cacheKey];Se!==void 0&&(ie[P.__cacheKey].usedTimes--,Se.usedTimes===0&&H(T)),P.__cacheKey=be,P.__webglTexture=ie[be].texture}return W}function $(P,T,W){return Math.floor(Math.floor(P/W)/T)}function ae(P,T,W,fe){const be=P.updateRanges;if(be.length===0)t.texSubImage2D(i.TEXTURE_2D,0,0,0,T.width,T.height,W,fe,T.data);else{be.sort((F,ne)=>F.start-ne.start);let Se=0;for(let F=1;F<be.length;F++){const ne=be[Se],Q=be[F],Te=ne.start+ne.count,xe=$(Q.start,T.width,4),we=$(ne.start,T.width,4);Q.start<=Te+1&&xe===we&&$(Q.start+Q.count-1,T.width,4)===xe?ne.count=Math.max(ne.count,Q.start+Q.count-ne.start):(++Se,be[Se]=Q)}be.length=Se+1;const Z=t.getParameter(i.UNPACK_ROW_LENGTH),ee=t.getParameter(i.UNPACK_SKIP_PIXELS),ve=t.getParameter(i.UNPACK_SKIP_ROWS);t.pixelStorei(i.UNPACK_ROW_LENGTH,T.width);for(let F=0,ne=be.length;F<ne;F++){const Q=be[F],Te=Math.floor(Q.start/4),xe=Math.ceil(Q.count/4),we=Te%T.width,Ve=Math.floor(Te/T.width),rt=xe,ge=1;t.pixelStorei(i.UNPACK_SKIP_PIXELS,we),t.pixelStorei(i.UNPACK_SKIP_ROWS,Ve),t.texSubImage2D(i.TEXTURE_2D,0,we,Ve,rt,ge,W,fe,T.data)}P.clearUpdateRanges(),t.pixelStorei(i.UNPACK_ROW_LENGTH,Z),t.pixelStorei(i.UNPACK_SKIP_PIXELS,ee),t.pixelStorei(i.UNPACK_SKIP_ROWS,ve)}}function oe(P,T,W){let fe=i.TEXTURE_2D;(T.isDataArrayTexture||T.isCompressedArrayTexture)&&(fe=i.TEXTURE_2D_ARRAY),T.isData3DTexture&&(fe=i.TEXTURE_3D);const ie=De(P,T),be=T.source;t.bindTexture(fe,P.__webglTexture,i.TEXTURE0+W);const Se=n.get(be);if(be.version!==Se.__version||ie===!0){if(t.activeTexture(i.TEXTURE0+W),(typeof ImageBitmap<"u"&&T.image instanceof ImageBitmap)===!1){const ge=ut.getPrimaries(ut.workingColorSpace),qe=T.colorSpace===ls?null:ut.getPrimaries(T.colorSpace),st=T.colorSpace===ls||ge===qe?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,T.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,T.premultiplyAlpha),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,st)}t.pixelStorei(i.UNPACK_ALIGNMENT,T.unpackAlignment);let ee=x(T.image,!1,s.maxTextureSize);ee=ze(T,ee);const ve=r.convert(T.format,T.colorSpace),F=r.convert(T.type);let ne=w(T.internalFormat,ve,F,T.normalized,T.colorSpace,T.isVideoTexture);le(fe,T);let Q;const Te=T.mipmaps,xe=T.isVideoTexture!==!0,we=Se.__version===void 0||ie===!0,Ve=be.dataReady,rt=S(T,ee);if(T.isDepthTexture)ne=_(T.format===Wi,T.type),we&&(xe?t.texStorage2D(i.TEXTURE_2D,1,ne,ee.width,ee.height):t.texImage2D(i.TEXTURE_2D,0,ne,ee.width,ee.height,0,ve,F,null));else if(T.isDataTexture)if(Te.length>0){xe&&we&&t.texStorage2D(i.TEXTURE_2D,rt,ne,Te[0].width,Te[0].height);for(let ge=0,qe=Te.length;ge<qe;ge++)Q=Te[ge],xe?Ve&&t.texSubImage2D(i.TEXTURE_2D,ge,0,0,Q.width,Q.height,ve,F,Q.data):t.texImage2D(i.TEXTURE_2D,ge,ne,Q.width,Q.height,0,ve,F,Q.data);T.generateMipmaps=!1}else xe?(we&&t.texStorage2D(i.TEXTURE_2D,rt,ne,ee.width,ee.height),Ve&&ae(T,ee,ve,F)):t.texImage2D(i.TEXTURE_2D,0,ne,ee.width,ee.height,0,ve,F,ee.data);else if(T.isCompressedTexture)if(T.isCompressedArrayTexture){xe&&we&&t.texStorage3D(i.TEXTURE_2D_ARRAY,rt,ne,Te[0].width,Te[0].height,ee.depth);for(let ge=0,qe=Te.length;ge<qe;ge++)if(Q=Te[ge],T.format!==jn)if(ve!==null)if(xe){if(Ve)if(T.layerUpdates.size>0){const st=Zf(Q.width,Q.height,T.format,T.type);for(const Ce of T.layerUpdates){const wt=Q.data.subarray(Ce*st/Q.data.BYTES_PER_ELEMENT,(Ce+1)*st/Q.data.BYTES_PER_ELEMENT);t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,ge,0,0,Ce,Q.width,Q.height,1,ve,wt)}}else t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,ge,0,0,0,Q.width,Q.height,ee.depth,ve,Q.data)}else t.compressedTexImage3D(i.TEXTURE_2D_ARRAY,ge,ne,Q.width,Q.height,ee.depth,0,Q.data,0,0);else Ge("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()");else xe?Ve&&t.texSubImage3D(i.TEXTURE_2D_ARRAY,ge,0,0,0,Q.width,Q.height,ee.depth,ve,F,Q.data):t.texImage3D(i.TEXTURE_2D_ARRAY,ge,ne,Q.width,Q.height,ee.depth,0,ve,F,Q.data);T.layerUpdates.size>0&&T.clearLayerUpdates()}else{xe&&we&&t.texStorage2D(i.TEXTURE_2D,rt,ne,Te[0].width,Te[0].height);for(let ge=0,qe=Te.length;ge<qe;ge++)Q=Te[ge],T.format!==jn?ve!==null?xe?Ve&&t.compressedTexSubImage2D(i.TEXTURE_2D,ge,0,0,Q.width,Q.height,ve,Q.data):t.compressedTexImage2D(i.TEXTURE_2D,ge,ne,Q.width,Q.height,0,Q.data):Ge("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()"):xe?Ve&&t.texSubImage2D(i.TEXTURE_2D,ge,0,0,Q.width,Q.height,ve,F,Q.data):t.texImage2D(i.TEXTURE_2D,ge,ne,Q.width,Q.height,0,ve,F,Q.data)}else if(T.isDataArrayTexture)if(xe){if(we&&t.texStorage3D(i.TEXTURE_2D_ARRAY,rt,ne,ee.width,ee.height,ee.depth),Ve)if(T.layerUpdates.size>0){const ge=Zf(ee.width,ee.height,T.format,T.type);for(const qe of T.layerUpdates){const st=ee.data.subarray(qe*ge/ee.data.BYTES_PER_ELEMENT,(qe+1)*ge/ee.data.BYTES_PER_ELEMENT);t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,qe,ee.width,ee.height,1,ve,F,st)}T.clearLayerUpdates()}else t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,0,ee.width,ee.height,ee.depth,ve,F,ee.data)}else t.texImage3D(i.TEXTURE_2D_ARRAY,0,ne,ee.width,ee.height,ee.depth,0,ve,F,ee.data);else if(T.isData3DTexture)xe?(we&&t.texStorage3D(i.TEXTURE_3D,rt,ne,ee.width,ee.height,ee.depth),Ve&&t.texSubImage3D(i.TEXTURE_3D,0,0,0,0,ee.width,ee.height,ee.depth,ve,F,ee.data)):t.texImage3D(i.TEXTURE_3D,0,ne,ee.width,ee.height,ee.depth,0,ve,F,ee.data);else if(T.isFramebufferTexture){if(we)if(xe)t.texStorage2D(i.TEXTURE_2D,rt,ne,ee.width,ee.height);else{let ge=ee.width,qe=ee.height;for(let st=0;st<rt;st++)t.texImage2D(i.TEXTURE_2D,st,ne,ge,qe,0,ve,F,null),ge>>=1,qe>>=1}}else if(T.isHTMLTexture){if("texElementImage2D"in i){const ge=i.canvas;if(ge.hasAttribute("layoutsubtree")||ge.setAttribute("layoutsubtree","true"),ee.parentNode!==ge){ge.appendChild(ee),u.add(T),ge.onpaint=qe=>{const st=qe.changedElements;for(const Ce of u)st.includes(Ce.image)&&(Ce.needsUpdate=!0)},ge.requestPaint();return}if(i.texElementImage2D.length===3)i.texElementImage2D(i.TEXTURE_2D,i.RGBA8,ee);else{const st=i.RGBA,Ce=i.RGBA,wt=i.UNSIGNED_BYTE;i.texElementImage2D(i.TEXTURE_2D,0,st,Ce,wt,ee)}i.texParameteri(i.TEXTURE_2D,i.TEXTURE_MIN_FILTER,i.LINEAR),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_S,i.CLAMP_TO_EDGE),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_T,i.CLAMP_TO_EDGE)}}else if(Te.length>0){if(xe&&we){const ge=Xe(Te[0]);t.texStorage2D(i.TEXTURE_2D,rt,ne,ge.width,ge.height)}for(let ge=0,qe=Te.length;ge<qe;ge++)Q=Te[ge],xe?Ve&&t.texSubImage2D(i.TEXTURE_2D,ge,0,0,ve,F,Q):t.texImage2D(i.TEXTURE_2D,ge,ne,ve,F,Q);T.generateMipmaps=!1}else if(xe){if(we){const ge=Xe(ee);t.texStorage2D(i.TEXTURE_2D,rt,ne,ge.width,ge.height)}Ve&&t.texSubImage2D(i.TEXTURE_2D,0,0,0,ve,F,ee)}else t.texImage2D(i.TEXTURE_2D,0,ne,ve,F,ee);y(T)&&T.mipmapsAutoUpdate===!0&&v(fe),Se.__version=be.version,T.onUpdate&&T.onUpdate(T)}P.__version=T.version}function _e(P,T,W){if(T.image.length!==6)return;const fe=De(P,T),ie=T.source;t.bindTexture(i.TEXTURE_CUBE_MAP,P.__webglTexture,i.TEXTURE0+W);const be=n.get(ie);if(ie.version!==be.__version||fe===!0){t.activeTexture(i.TEXTURE0+W);const Se=ut.getPrimaries(ut.workingColorSpace),Z=T.colorSpace===ls?null:ut.getPrimaries(T.colorSpace),ee=T.colorSpace===ls||Se===Z?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,T.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,T.premultiplyAlpha),t.pixelStorei(i.UNPACK_ALIGNMENT,T.unpackAlignment),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,ee);const ve=T.isCompressedTexture||T.image[0].isCompressedTexture,F=T.image[0]&&T.image[0].isDataTexture,ne=[];for(let Ce=0;Ce<6;Ce++)!ve&&!F?ne[Ce]=x(T.image[Ce],!0,s.maxCubemapSize):ne[Ce]=F?T.image[Ce].image:T.image[Ce],ne[Ce]=ze(T,ne[Ce]);const Q=ne[0],Te=r.convert(T.format,T.colorSpace),xe=r.convert(T.type);let we=w(T.internalFormat,Te,xe,T.normalized,T.colorSpace);const Ve=T.isVideoTexture!==!0,rt=be.__version===void 0||fe===!0,ge=ie.dataReady;let qe=S(T,Q);le(i.TEXTURE_CUBE_MAP,T);let st;if(T.isDepthTexture){if(we=_(T.format===Wi,T.type),rt)if(Ve)t.texStorage2D(i.TEXTURE_CUBE_MAP,1,we,Q.width,Q.height);else for(let Ce=0;Ce<6;Ce++)t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,0,we,Q.width,Q.height,0,Te,xe,null)}else if(ve){Ve&&rt&&t.texStorage2D(i.TEXTURE_CUBE_MAP,qe,we,Q.width,Q.height);for(let Ce=0;Ce<6;Ce++){st=ne[Ce].mipmaps;for(let wt=0;wt<st.length;wt++){const Zt=st[wt];T.format!==jn?Te!==null?Ve?ge&&t.compressedTexSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt,0,0,Zt.width,Zt.height,Te,Zt.data):t.compressedTexImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt,we,Zt.width,Zt.height,0,Zt.data):Ge("WebGLRenderer: Attempt to load unsupported compressed texture format in .setTextureCube()"):Ve?ge&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt,0,0,Zt.width,Zt.height,Te,xe,Zt.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt,we,Zt.width,Zt.height,0,Te,xe,Zt.data)}}}else{if(st=T.mipmaps,Ve&&rt){st.length>0&&qe++;const Ce=Xe(ne[0]);t.texStorage2D(i.TEXTURE_CUBE_MAP,qe,we,Ce.width,Ce.height)}for(let Ce=0;Ce<6;Ce++)if(F){Ve?ge&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,0,0,0,ne[Ce].width,ne[Ce].height,Te,xe,ne[Ce].data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,0,we,ne[Ce].width,ne[Ce].height,0,Te,xe,ne[Ce].data);for(let wt=0;wt<st.length;wt++){const Yi=st[wt].image[Ce].image;Ve?ge&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt+1,0,0,Yi.width,Yi.height,Te,xe,Yi.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt+1,we,Yi.width,Yi.height,0,Te,xe,Yi.data)}}else{Ve?ge&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,0,0,0,Te,xe,ne[Ce]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,0,we,Te,xe,ne[Ce]);for(let wt=0;wt<st.length;wt++){const Zt=st[wt];Ve?ge&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt+1,0,0,Te,xe,Zt.image[Ce]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Ce,wt+1,we,Te,xe,Zt.image[Ce])}}}y(T)&&T.mipmapsAutoUpdate===!0&&v(i.TEXTURE_CUBE_MAP),be.__version=ie.version,T.onUpdate&&T.onUpdate(T)}P.__version=T.version}function ue(P,T,W,fe,ie,be){const Se=r.convert(W.format,W.colorSpace),Z=r.convert(W.type),ee=w(W.internalFormat,Se,Z,W.normalized,W.colorSpace),ve=n.get(T),F=n.get(W);if(F.__renderTarget=T,!ve.__hasExternalTextures){const ne=Math.max(1,T.width>>be),Q=Math.max(1,T.height>>be);ie===i.TEXTURE_3D||ie===i.TEXTURE_2D_ARRAY?t.texImage3D(ie,be,ee,ne,Q,T.depth,0,Se,Z,null):t.texImage2D(ie,be,ee,ne,Q,0,Se,Z,null)}t.bindFramebuffer(i.FRAMEBUFFER,P),ye(T)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,fe,ie,F.__webglTexture,0,gt(T)):(ie===i.TEXTURE_2D||ie>=i.TEXTURE_CUBE_MAP_POSITIVE_X&&ie<=i.TEXTURE_CUBE_MAP_NEGATIVE_Z)&&i.framebufferTexture2D(i.FRAMEBUFFER,fe,ie,F.__webglTexture,be),t.bindFramebuffer(i.FRAMEBUFFER,null)}function je(P,T,W){if(i.bindRenderbuffer(i.RENDERBUFFER,P),T.depthBuffer){const fe=T.depthTexture,ie=fe&&fe.isDepthTexture?fe.type:null,be=_(T.stencilBuffer,ie),Se=T.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;ye(T)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,gt(T),be,T.width,T.height):W?i.renderbufferStorageMultisample(i.RENDERBUFFER,gt(T),be,T.width,T.height):i.renderbufferStorage(i.RENDERBUFFER,be,T.width,T.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,Se,i.RENDERBUFFER,P)}else{const fe=T.textures;for(let ie=0;ie<fe.length;ie++){const be=fe[ie],Se=r.convert(be.format,be.colorSpace),Z=r.convert(be.type),ee=w(be.internalFormat,Se,Z,be.normalized,be.colorSpace);ye(T)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,gt(T),ee,T.width,T.height):W?i.renderbufferStorageMultisample(i.RENDERBUFFER,gt(T),ee,T.width,T.height):i.renderbufferStorage(i.RENDERBUFFER,ee,T.width,T.height)}}i.bindRenderbuffer(i.RENDERBUFFER,null)}function Ie(P,T,W){const fe=T.isWebGLCubeRenderTarget===!0;if(t.bindFramebuffer(i.FRAMEBUFFER,P),!(T.depthTexture&&T.depthTexture.isDepthTexture))throw new Error("THREE.WebGLTextures: renderTarget.depthTexture must be an instance of THREE.DepthTexture.");const ie=n.get(T.depthTexture);ie.__renderTarget=T;const be=fe?T.depthTexture.image[0]:T.depthTexture.image;(!ie.__webglTexture||be.width!==T.width||be.height!==T.height)&&(be.width=T.width,be.height=T.height,T.depthTexture.needsUpdate=!0),fe?de(T.depthTexture,0):ce(T.depthTexture,0);const Se=ie.__webglTexture,Z=gt(T),ee=fe?i.TEXTURE_CUBE_MAP_POSITIVE_X+W:i.TEXTURE_2D,ve=T.depthTexture.format===Wi?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;if(T.depthTexture.format===us)ye(T)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ve,ee,Se,0,Z):i.framebufferTexture2D(i.FRAMEBUFFER,ve,ee,Se,0);else if(T.depthTexture.format===Wi)ye(T)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ve,ee,Se,0,Z):i.framebufferTexture2D(i.FRAMEBUFFER,ve,ee,Se,0);else throw new Error("THREE.WebGLTextures: Unknown depthTexture format.")}function Ze(P){const T=n.get(P),W=P.isWebGLCubeRenderTarget===!0;if(T.__boundDepthTexture!==P.depthTexture){const fe=P.depthTexture;if(T.__depthDisposeCallback&&T.__depthDisposeCallback(),fe){const ie=()=>{delete T.__boundDepthTexture,delete T.__depthDisposeCallback,fe.removeEventListener("dispose",ie)};fe.addEventListener("dispose",ie),T.__depthDisposeCallback=ie}T.__boundDepthTexture=fe}if(P.depthTexture&&!T.__autoAllocateDepthBuffer)if(W)for(let fe=0;fe<6;fe++)Ie(T.__webglFramebuffer[fe],P,fe);else P.texture.mipmaps.length>0?Ie(T.__webglFramebuffer[0],P,0):Ie(T.__webglFramebuffer,P,0);else if(W){T.__webglDepthbuffer=[];for(let fe=0;fe<6;fe++)if(t.bindFramebuffer(i.FRAMEBUFFER,T.__webglFramebuffer[fe]),T.__webglDepthbuffer[fe]===void 0)T.__webglDepthbuffer[fe]=i.createRenderbuffer(),je(T.__webglDepthbuffer[fe],P,!1);else{const ie=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,be=T.__webglDepthbuffer[fe];i.bindRenderbuffer(i.RENDERBUFFER,be),i.framebufferRenderbuffer(i.FRAMEBUFFER,ie,i.RENDERBUFFER,be)}}else if(P.texture.mipmaps.length>0?t.bindFramebuffer(i.FRAMEBUFFER,T.__webglFramebuffer[0]):t.bindFramebuffer(i.FRAMEBUFFER,T.__webglFramebuffer),T.__webglDepthbuffer===void 0)T.__webglDepthbuffer=i.createRenderbuffer(),je(T.__webglDepthbuffer,P,!1);else{const ie=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,be=T.__webglDepthbuffer;i.bindRenderbuffer(i.RENDERBUFFER,be),i.framebufferRenderbuffer(i.FRAMEBUFFER,ie,i.RENDERBUFFER,be)}t.bindFramebuffer(i.FRAMEBUFFER,null)}function tt(P,T,W){const fe=n.get(P);T!==void 0&&ue(fe.__webglFramebuffer,P,P.texture,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,0),W!==void 0&&Ze(P)}function lt(P){const T=P.texture,W=n.get(P),fe=n.get(T);P.addEventListener("dispose",N),L(P);const ie=P.textures,be=P.isWebGLCubeRenderTarget===!0,Se=ie.length>1;if(Se||(fe.__webglTexture===void 0&&(fe.__webglTexture=i.createTexture()),fe.__version=T.version,a.memory.textures++),be){W.__webglFramebuffer=[];for(let Z=0;Z<6;Z++)if(T.mipmaps.length>0){W.__webglFramebuffer[Z]=[];for(let ee=0;ee<T.mipmaps.length;ee++)W.__webglFramebuffer[Z][ee]=i.createFramebuffer()}else W.__webglFramebuffer[Z]=i.createFramebuffer()}else{if(T.mipmaps.length>0){W.__webglFramebuffer=[];for(let Z=0;Z<T.mipmaps.length;Z++)W.__webglFramebuffer[Z]=i.createFramebuffer()}else W.__webglFramebuffer=i.createFramebuffer();if(Se)for(let Z=0,ee=ie.length;Z<ee;Z++){const ve=n.get(ie[Z]);ve.__webglTexture===void 0&&(ve.__webglTexture=i.createTexture(),a.memory.textures++)}if(P.samples>0&&ye(P)===!1){W.__webglMultisampledFramebuffer=i.createFramebuffer(),W.__webglColorRenderbuffer=[],t.bindFramebuffer(i.FRAMEBUFFER,W.__webglMultisampledFramebuffer);for(let Z=0;Z<ie.length;Z++){const ee=ie[Z];W.__webglColorRenderbuffer[Z]=i.createRenderbuffer(),i.bindRenderbuffer(i.RENDERBUFFER,W.__webglColorRenderbuffer[Z]);const ve=r.convert(ee.format,ee.colorSpace),F=r.convert(ee.type),ne=w(ee.internalFormat,ve,F,ee.normalized,ee.colorSpace,P.isXRRenderTarget===!0),Q=gt(P);i.renderbufferStorageMultisample(i.RENDERBUFFER,Q,ne,P.width,P.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+Z,i.RENDERBUFFER,W.__webglColorRenderbuffer[Z])}i.bindRenderbuffer(i.RENDERBUFFER,null),P.depthBuffer&&(W.__webglDepthRenderbuffer=i.createRenderbuffer(),je(W.__webglDepthRenderbuffer,P,!0)),t.bindFramebuffer(i.FRAMEBUFFER,null)}}if(be){t.bindTexture(i.TEXTURE_CUBE_MAP,fe.__webglTexture),le(i.TEXTURE_CUBE_MAP,T);for(let Z=0;Z<6;Z++)if(T.mipmaps.length>0)for(let ee=0;ee<T.mipmaps.length;ee++)ue(W.__webglFramebuffer[Z][ee],P,T,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+Z,ee);else ue(W.__webglFramebuffer[Z],P,T,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+Z,0);y(T)?v(i.TEXTURE_CUBE_MAP):T.mipmaps.length>0&&i.texParameteri(i.TEXTURE_CUBE_MAP,i.TEXTURE_MAX_LEVEL,T.mipmaps.length-1),t.unbindTexture()}else if(Se){for(let Z=0,ee=ie.length;Z<ee;Z++){const ve=ie[Z],F=n.get(ve);let ne=i.TEXTURE_2D;(P.isWebGL3DRenderTarget||P.isWebGLArrayRenderTarget)&&(ne=P.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture(ne,F.__webglTexture),le(ne,ve),ue(W.__webglFramebuffer,P,ve,i.COLOR_ATTACHMENT0+Z,ne,0),y(ve)&&v(ne)}t.unbindTexture()}else{let Z=i.TEXTURE_2D;if((P.isWebGL3DRenderTarget||P.isWebGLArrayRenderTarget)&&(Z=P.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture(Z,fe.__webglTexture),le(Z,T),T.mipmaps.length>0)for(let ee=0;ee<T.mipmaps.length;ee++)ue(W.__webglFramebuffer[ee],P,T,i.COLOR_ATTACHMENT0,Z,ee);else ue(W.__webglFramebuffer,P,T,i.COLOR_ATTACHMENT0,Z,0);y(T)?v(Z):T.mipmaps.length>0&&i.texParameteri(Z,i.TEXTURE_MAX_LEVEL,T.mipmaps.length-1),t.unbindTexture()}P.depthBuffer&&Ze(P)}function O(P){const T=P.textures;for(let W=0,fe=T.length;W<fe;W++){const ie=T[W];if(y(ie)&&ie.mipmapsAutoUpdate===!0){const be=M(P),Se=n.get(ie).__webglTexture;t.bindTexture(be,Se),v(be),t.unbindTexture()}}}const mt=[];function Je(P){if(P.samples>0){if(ye(P)===!1){const T=P.textures,W=P.width,fe=P.height;let ie=i.COLOR_BUFFER_BIT;const be=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,Se=n.get(P),Z=T.length>1;if(Z)for(let ve=0;ve<T.length;ve++)t.bindFramebuffer(i.FRAMEBUFFER,Se.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ve,i.RENDERBUFFER,null),t.bindFramebuffer(i.FRAMEBUFFER,Se.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ve,i.TEXTURE_2D,null,0);t.bindFramebuffer(i.READ_FRAMEBUFFER,Se.__webglMultisampledFramebuffer),P.texture.mipmaps.length>0?t.bindFramebuffer(i.DRAW_FRAMEBUFFER,Se.__webglFramebuffer[0]):t.bindFramebuffer(i.DRAW_FRAMEBUFFER,Se.__webglFramebuffer);for(let ve=0;ve<T.length;ve++){if(P.resolveDepthBuffer&&(P.depthBuffer&&(ie|=i.DEPTH_BUFFER_BIT),P.stencilBuffer&&P.resolveStencilBuffer&&(ie|=i.STENCIL_BUFFER_BIT)),Z){i.framebufferRenderbuffer(i.READ_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.RENDERBUFFER,Se.__webglColorRenderbuffer[ve]);const F=n.get(T[ve]).__webglTexture;i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,F,0)}i.blitFramebuffer(0,0,W,fe,0,0,W,fe,ie,i.NEAREST),l===!0&&(mt.length=0,mt.push(i.COLOR_ATTACHMENT0+ve),P.depthBuffer&&P.storeMultisampledDepthBuffer===!1&&mt.push(be),i.invalidateFramebuffer(i.READ_FRAMEBUFFER,mt))}if(t.bindFramebuffer(i.READ_FRAMEBUFFER,null),t.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),Z)for(let ve=0;ve<T.length;ve++){t.bindFramebuffer(i.FRAMEBUFFER,Se.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ve,i.RENDERBUFFER,Se.__webglColorRenderbuffer[ve]);const F=n.get(T[ve]).__webglTexture;t.bindFramebuffer(i.FRAMEBUFFER,Se.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ve,i.TEXTURE_2D,F,0)}t.bindFramebuffer(i.DRAW_FRAMEBUFFER,Se.__webglMultisampledFramebuffer)}else if(P.depthBuffer&&P.storeMultisampledDepthBuffer===!1&&l){const T=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;i.invalidateFramebuffer(i.DRAW_FRAMEBUFFER,[T])}}}function gt(P){return Math.min(s.maxSamples,P.samples)}function ye(P){const T=n.get(P);return P.samples>0&&e.has("WEBGL_multisampled_render_to_texture")===!0&&T.__useRenderToTexture!==!1}function At(P){const T=a.render.frame;h.get(P)!==T&&(h.set(P,T),P.update())}function ze(P,T){const W=P.colorSpace,fe=P.format,ie=P.type;return P.isCompressedTexture===!0||P.isVideoTexture===!0||W!==Cn&&W!==ls&&(ut.getTransfer(W)===Tt?(fe!==jn||ie!==En)&&Ge("WebGLTextures: sRGB encoded textures have to use RGBAFormat and UnsignedByteType."):Ke("WebGLTextures: Unsupported texture color space:",W)),T}function Xe(P){return typeof HTMLImageElement<"u"&&P instanceof HTMLImageElement?(c.width=P.naturalWidth||P.width,c.height=P.naturalHeight||P.height):typeof VideoFrame<"u"&&P instanceof VideoFrame?(c.width=P.displayWidth,c.height=P.displayHeight):(c.width=P.width,c.height=P.height),c}this.allocateTextureUnit=he,this.resetTextureUnits=j,this.getTextureUnits=Y,this.setTextureUnits=pe,this.setTexture2D=ce,this.setTexture2DArray=Me,this.setTexture3D=Re,this.setTextureCube=de,this.rebindTextures=tt,this.setupRenderTarget=lt,this.updateRenderTargetMipmap=O,this.updateMultisampleRenderTarget=Je,this.setupDepthRenderbuffer=Ze,this.setupFrameBufferTexture=ue,this.useMultisampledRTT=ye,this.dispose=U}function kM(i,e){function t(n,s=ls){let r;const a=ut.getTransfer(s);if(n===En)return i.UNSIGNED_BYTE;if(n===Fu)return i.UNSIGNED_SHORT_4_4_4_4;if(n===Uu)return i.UNSIGNED_SHORT_5_5_5_1;if(n===Hm)return i.UNSIGNED_INT_5_9_9_9_REV;if(n===Vm)return i.UNSIGNED_INT_10F_11F_11F_REV;if(n===zm)return i.BYTE;if(n===Gm)return i.SHORT;if(n===Ba)return i.UNSIGNED_SHORT;if(n===Iu)return i.INT;if(n===wi)return i.UNSIGNED_INT;if(n===An)return i.FLOAT;if(n===$t)return i.HALF_FLOAT;if(n===Wm)return i.ALPHA;if(n===qm)return i.RGB;if(n===jn)return i.RGBA;if(n===us)return i.DEPTH_COMPONENT;if(n===Wi)return i.DEPTH_STENCIL;if(n===Ou)return i.RED;if(n===ku)return i.RED_INTEGER;if(n===ks)return i.RG;if(n===Bu)return i.RG_INTEGER;if(n===zu)return i.RGBA_INTEGER;if(n===rl||n===al||n===ol||n===ll)if(a===Tt)if(r=e.get("WEBGL_compressed_texture_s3tc_srgb"),r!==null){if(n===rl)return r.COMPRESSED_SRGB_S3TC_DXT1_EXT;if(n===al)return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT;if(n===ol)return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT;if(n===ll)return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT}else return null;else if(r=e.get("WEBGL_compressed_texture_s3tc"),r!==null){if(n===rl)return r.COMPRESSED_RGB_S3TC_DXT1_EXT;if(n===al)return r.COMPRESSED_RGBA_S3TC_DXT1_EXT;if(n===ol)return r.COMPRESSED_RGBA_S3TC_DXT3_EXT;if(n===ll)return r.COMPRESSED_RGBA_S3TC_DXT5_EXT}else return null;if(n===Th||n===Eh||n===Ah||n===Rh)if(r=e.get("WEBGL_compressed_texture_pvrtc"),r!==null){if(n===Th)return r.COMPRESSED_RGB_PVRTC_4BPPV1_IMG;if(n===Eh)return r.COMPRESSED_RGB_PVRTC_2BPPV1_IMG;if(n===Ah)return r.COMPRESSED_RGBA_PVRTC_4BPPV1_IMG;if(n===Rh)return r.COMPRESSED_RGBA_PVRTC_2BPPV1_IMG}else return null;if(n===Ch||n===Ph||n===Lh||n===Dh||n===Nh||n===xl||n===Ih)if(r=e.get("WEBGL_compressed_texture_etc"),r!==null){if(n===Ch||n===Ph)return a===Tt?r.COMPRESSED_SRGB8_ETC2:r.COMPRESSED_RGB8_ETC2;if(n===Lh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ETC2_EAC:r.COMPRESSED_RGBA8_ETC2_EAC;if(n===Dh)return r.COMPRESSED_R11_EAC;if(n===Nh)return r.COMPRESSED_SIGNED_R11_EAC;if(n===xl)return r.COMPRESSED_RG11_EAC;if(n===Ih)return r.COMPRESSED_SIGNED_RG11_EAC}else return null;if(n===Fh||n===Uh||n===Oh||n===kh||n===Bh||n===zh||n===Gh||n===Hh||n===Vh||n===Wh||n===qh||n===Xh||n===jh||n===Kh)if(r=e.get("WEBGL_compressed_texture_astc"),r!==null){if(n===Fh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_4x4_KHR:r.COMPRESSED_RGBA_ASTC_4x4_KHR;if(n===Uh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_5x4_KHR:r.COMPRESSED_RGBA_ASTC_5x4_KHR;if(n===Oh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_5x5_KHR:r.COMPRESSED_RGBA_ASTC_5x5_KHR;if(n===kh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_6x5_KHR:r.COMPRESSED_RGBA_ASTC_6x5_KHR;if(n===Bh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_6x6_KHR:r.COMPRESSED_RGBA_ASTC_6x6_KHR;if(n===zh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x5_KHR:r.COMPRESSED_RGBA_ASTC_8x5_KHR;if(n===Gh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x6_KHR:r.COMPRESSED_RGBA_ASTC_8x6_KHR;if(n===Hh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x8_KHR:r.COMPRESSED_RGBA_ASTC_8x8_KHR;if(n===Vh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x5_KHR:r.COMPRESSED_RGBA_ASTC_10x5_KHR;if(n===Wh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x6_KHR:r.COMPRESSED_RGBA_ASTC_10x6_KHR;if(n===qh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x8_KHR:r.COMPRESSED_RGBA_ASTC_10x8_KHR;if(n===Xh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x10_KHR:r.COMPRESSED_RGBA_ASTC_10x10_KHR;if(n===jh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_12x10_KHR:r.COMPRESSED_RGBA_ASTC_12x10_KHR;if(n===Kh)return a===Tt?r.COMPRESSED_SRGB8_ALPHA8_ASTC_12x12_KHR:r.COMPRESSED_RGBA_ASTC_12x12_KHR}else return null;if(n===$h||n===Yh||n===Jh)if(r=e.get("EXT_texture_compression_bptc"),r!==null){if(n===$h)return a===Tt?r.COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT:r.COMPRESSED_RGBA_BPTC_UNORM_EXT;if(n===Yh)return r.COMPRESSED_RGB_BPTC_SIGNED_FLOAT_EXT;if(n===Jh)return r.COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT}else return null;if(n===Zh||n===Qh||n===yl||n===eu)if(r=e.get("EXT_texture_compression_rgtc"),r!==null){if(n===Zh)return r.COMPRESSED_RED_RGTC1_EXT;if(n===Qh)return r.COMPRESSED_SIGNED_RED_RGTC1_EXT;if(n===yl)return r.COMPRESSED_RED_GREEN_RGTC2_EXT;if(n===eu)return r.COMPRESSED_SIGNED_RED_GREEN_RGTC2_EXT}else return null;return n===Os?i.UNSIGNED_INT_24_8:i[n]!==void 0?i[n]:null}return{convert:t}}const BM=`
void main() {

	gl_Position = vec4( position, 1.0 );

}`,zM=`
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

}`;class GM{constructor(){this.texture=null,this.mesh=null,this.depthNear=0,this.depthFar=0}init(e,t){if(this.texture===null){const n=new f0(e.texture);(e.depthNear!==t.depthNear||e.depthFar!==t.depthFar)&&(this.depthNear=e.depthNear,this.depthFar=e.depthFar),this.texture=n}}getMesh(e){if(this.texture!==null&&this.mesh===null){const t=e.cameras[0].viewport,n=new kt({vertexShader:BM,fragmentShader:zM,uniforms:{depthColor:{value:this.texture},depthWidth:{value:t.z},depthHeight:{value:t.w}}});this.mesh=new ht(new Jn(20,20),n)}return this.mesh}reset(){this.texture=null,this.mesh=null}getDepthTexture(){return this.texture}}class HM extends ps{constructor(e,t){super();const n=this;let s=null,r=1,a=null,o="local-floor",l=1,c=null,h=null,u=null,d=null,f=null,m=null;const b=typeof XRWebGLBinding<"u",g=new GM,p={},x=t.getContextAttributes();let y=null,v=null;const M=[],w=[],_=new re;let S=null,L=null;const A=new Tn;A.viewport=new Lt;const R=new Tn;R.viewport=new Lt;const N=[A,R],I=new W_;let C=null,U=null;this.cameraAutoUpdate=!0,this.enabled=!1,this.isPresenting=!1,this.getController=function(V){let ce=M[V];return ce===void 0&&(ce=new gc,M[V]=ce),ce.getTargetRaySpace()},this.getControllerGrip=function(V){let ce=M[V];return ce===void 0&&(ce=new gc,M[V]=ce),ce.getGripSpace()},this.getHand=function(V){let ce=M[V];return ce===void 0&&(ce=new gc,M[V]=ce),ce.getHandSpace()};function B(V){const ce=w.indexOf(V.inputSource);if(ce===-1)return;const Me=M[ce];Me!==void 0&&(Me.update(V.inputSource,V.frame,c||a),Me.dispatchEvent({type:V.type,data:V.inputSource}))}function H(){s.removeEventListener("select",B),s.removeEventListener("selectstart",B),s.removeEventListener("selectend",B),s.removeEventListener("squeeze",B),s.removeEventListener("squeezestart",B),s.removeEventListener("squeezeend",B),s.removeEventListener("end",H),s.removeEventListener("inputsourceschange",J);for(let V=0;V<M.length;V++){const ce=w[V];ce!==null&&(w[V]=null,M[V].disconnect(ce))}C=null,U=null,g.reset();for(const V in p)delete p[V];if(e.setRenderTarget(y),f=null,d=null,u=null,s=null,v=null,he.stop(),n.isPresenting=!1,e.setPixelRatio(S),e.setSize(_.width,_.height,!1),L!==null){const V=L.camera;V.fov=L.fov,V.zoom=L.zoom,V.updateProjectionMatrix(),L=null}n.dispatchEvent({type:"sessionend"})}this.setFramebufferScaleFactor=function(V){r=V,n.isPresenting===!0&&Ge("WebXRManager: Cannot change framebuffer scale while presenting.")},this.setReferenceSpaceType=function(V){o=V,n.isPresenting===!0&&Ge("WebXRManager: Cannot change reference space type while presenting.")},this.getReferenceSpace=function(){return c||a},this.setReferenceSpace=function(V){c=V},this.getBaseLayer=function(){return d!==null?d:f},this.getBinding=function(){return u===null&&b&&(u=new XRWebGLBinding(s,t)),u},this.getFrame=function(){return m},this.getSession=function(){return s},this.setSession=async function(V){if(s=V,s!==null){if(y=e.getRenderTarget(),s.addEventListener("select",B),s.addEventListener("selectstart",B),s.addEventListener("selectend",B),s.addEventListener("squeeze",B),s.addEventListener("squeezestart",B),s.addEventListener("squeezeend",B),s.addEventListener("end",H),s.addEventListener("inputsourceschange",J),x.xrCompatible!==!0&&await t.makeXRCompatible(),S=e.getPixelRatio(),e.getSize(_),b&&"createProjectionLayer"in XRWebGLBinding.prototype){let Me=null,Re=null,de=null;x.depth&&(de=x.stencil?t.DEPTH24_STENCIL8:t.DEPTH_COMPONENT24,Me=x.stencil?Wi:us,Re=x.stencil?Os:wi);const me={colorFormat:t.RGBA8,depthFormat:de,scaleFactor:r};u=this.getBinding(),d=u.createProjectionLayer(me),s.updateRenderState({layers:[d]}),e.setPixelRatio(1),e.setSize(d.textureWidth,d.textureHeight,!1),v=new yn(d.textureWidth,d.textureHeight,{format:jn,type:En,depthTexture:new zs(d.textureWidth,d.textureHeight,Re,void 0,void 0,void 0,void 0,void 0,void 0,Me),stencilBuffer:x.stencil,colorSpace:e.outputColorSpace,samples:x.antialias?4:0,resolveDepthBuffer:d.ignoreDepthValues===!1,resolveStencilBuffer:d.ignoreDepthValues===!1,storeMultisampledDepthBuffer:d.ignoreDepthValues===!1,storeMultisampledStencilBuffer:d.ignoreDepthValues===!1})}else{const Me={antialias:x.antialias,alpha:!0,depth:x.depth,stencil:x.stencil,framebufferScaleFactor:r};f=new XRWebGLLayer(s,t,Me),s.updateRenderState({baseLayer:f}),e.setPixelRatio(1),e.setSize(f.framebufferWidth,f.framebufferHeight,!1),v=new yn(f.framebufferWidth,f.framebufferHeight,{format:jn,type:En,colorSpace:e.outputColorSpace,stencilBuffer:x.stencil,resolveDepthBuffer:f.ignoreDepthValues===!1,resolveStencilBuffer:f.ignoreDepthValues===!1,storeMultisampledDepthBuffer:f.ignoreDepthValues===!1,storeMultisampledStencilBuffer:f.ignoreDepthValues===!1})}v.isXRRenderTarget=!0,this.setFoveation(l),c=null,a=await s.requestReferenceSpace(o),he.setContext(s),he.start(),n.isPresenting=!0,n.dispatchEvent({type:"sessionstart"})}},this.getEnvironmentBlendMode=function(){if(s!==null)return s.environmentBlendMode},this.getDepthTexture=function(){return g.getDepthTexture()};function J(V){for(let ce=0;ce<V.removed.length;ce++){const Me=V.removed[ce],Re=w.indexOf(Me);Re>=0&&(w[Re]=null,M[Re].disconnect(Me))}for(let ce=0;ce<V.added.length;ce++){const Me=V.added[ce];let Re=w.indexOf(Me);if(Re===-1){for(let me=0;me<M.length;me++)if(me>=w.length){w.push(Me),Re=me;break}else if(w[me]===null){w[me]=Me,Re=me;break}if(Re===-1)break}const de=M[Re];de&&de.connect(Me)}}function G(V,ce){ce===null?V.matrixWorld.copy(V.matrix):V.matrixWorld.multiplyMatrices(ce.matrixWorld,V.matrix),V.matrixWorldInverse.copy(V.matrixWorld).invert()}this.updateCamera=function(V){if(s===null)return;let ce=V.near,Me=V.far;g.texture!==null&&(g.depthNear>0&&(ce=g.depthNear),g.depthFar>0&&(Me=g.depthFar)),I.near=R.near=A.near=ce,I.far=R.far=A.far=Me,(C!==I.near||U!==I.far)&&(s.updateRenderState({depthNear:I.near,depthFar:I.far}),C=I.near,U=I.far),I.layers.mask=V.layers.mask|6,A.layers.mask=I.layers.mask&-5,R.layers.mask=I.layers.mask&-3;const Re=V.parent,de=I.cameras;G(I,Re);for(let me=0;me<de.length;me++)G(de[me],Re);I.projectionMatrix.copy(A.projectionMatrix),I.projectionMatrixInverse.copy(A.projectionMatrixInverse),L===null&&V.isPerspectiveCamera&&(L={camera:V,fov:V.fov,zoom:V.zoom}),j(V,I,Re)};function j(V,ce,Me){Me===null?V.matrix.copy(ce.matrixWorld):(V.matrix.copy(Me.matrixWorld),V.matrix.invert(),V.matrix.multiply(ce.matrixWorld)),V.matrix.decompose(V.position,V.quaternion,V.scale),V.updateMatrixWorld(!0),V.projectionMatrix.copy(ce.projectionMatrix),V.projectionMatrixInverse.copy(ce.projectionMatrixInverse),V.isPerspectiveCamera&&(V.fov=Nr*2*Math.atan(1/V.projectionMatrix.elements[5]),V.zoom=1)}this.getCamera=function(){return I},this.getFoveation=function(){if(!(d===null&&f===null))return l},this.setFoveation=function(V){l=V,d!==null&&(d.fixedFoveation=V),f!==null&&f.fixedFoveation!==void 0&&(f.fixedFoveation=V)},this.hasDepthSensing=function(){return g.texture!==null},this.getDepthSensingMesh=function(){return g.getMesh(I)},this.getCameraTexture=function(V){return p[V]};let Y=null;function pe(V,ce){if(h=ce.getViewerPose(c||a),m=ce,h!==null){const Me=h.views;f!==null&&(e.setRenderTargetFramebuffer(v,f.framebuffer),e.setRenderTarget(v));let Re=!1;Me.length!==I.cameras.length&&(I.cameras.length=0,Re=!0);for(let se=0;se<Me.length;se++){const le=Me[se];let De=null;if(f!==null)De=f.getViewport(le);else{const ae=u.getViewSubImage(d,le);De=ae.viewport,se===0&&(e.setRenderTargetTextures(v,ae.colorTexture,ae.depthStencilTexture),e.setRenderTarget(v))}let $=N[se];$===void 0&&($=new Tn,$.layers.enable(se),$.viewport=new Lt,N[se]=$),$.matrix.fromArray(le.transform.matrix),$.matrix.decompose($.position,$.quaternion,$.scale),$.projectionMatrix.fromArray(le.projectionMatrix),$.projectionMatrixInverse.copy($.projectionMatrix).invert(),$.viewport.set(De.x,De.y,De.width,De.height),se===0&&(I.matrix.copy($.matrix),I.matrix.decompose(I.position,I.quaternion,I.scale)),Re===!0&&I.cameras.push($)}const de=s.enabledFeatures;if(de&&de.includes("depth-sensing")&&s.depthUsage=="gpu-optimized"&&b){u=n.getBinding();const se=u.getDepthInformation(Me[0]);se&&se.isValid&&se.texture&&g.init(se,s.renderState)}if(de&&de.includes("camera-access")&&b){e.state.unbindTexture(),u=n.getBinding();for(let se=0;se<Me.length;se++){const le=Me[se].camera;if(le){let De=p[le];De||(De=new f0,p[le]=De);const $=u.getCameraImage(le);De.sourceTexture=$}}}}for(let Me=0;Me<M.length;Me++){const Re=w[Me],de=M[Me];Re!==null&&de!==void 0&&de.update(Re,ce,c||a)}Y&&Y(V,ce),ce.detectedPlanes&&n.dispatchEvent({type:"planesdetected",data:ce}),m=null}const he=new P0;he.setAnimationLoop(pe),this.setAnimationLoop=function(V){Y=V},this.dispose=function(){}}}const VM=new Ye,z0=new nt;z0.set(-1,0,0,0,1,0,0,0,1);function WM(i,e){function t(g,p){g.matrixAutoUpdate===!0&&g.updateMatrix(),p.value.copy(g.matrix)}function n(g,p){p.color.getRGB(g.fogColor.value,w0(i)),p.isFog?(g.fogNear.value=p.near,g.fogFar.value=p.far):p.isFogExp2&&(g.fogDensity.value=p.density)}function s(g,p,x,y,v){p.isNodeMaterial?p.uniformsNeedUpdate=!1:p.isMeshBasicMaterial?r(g,p):p.isMeshLambertMaterial?(r(g,p),p.envMap&&(g.envMapIntensity.value=p.envMapIntensity)):p.isMeshToonMaterial?(r(g,p),u(g,p)):p.isMeshPhongMaterial?(r(g,p),h(g,p),p.envMap&&(g.envMapIntensity.value=p.envMapIntensity)):p.isMeshStandardMaterial?(r(g,p),d(g,p),p.isMeshPhysicalMaterial&&f(g,p,v)):p.isMeshMatcapMaterial?(r(g,p),m(g,p)):p.isMeshDepthMaterial?r(g,p):p.isMeshDistanceMaterial?(r(g,p),b(g,p)):p.isMeshNormalMaterial?r(g,p):p.isLineBasicMaterial?(a(g,p),p.isLineDashedMaterial&&o(g,p)):p.isPointsMaterial?l(g,p,x,y):p.isSpriteMaterial?c(g,p):p.isShadowMaterial?(g.color.value.copy(p.color),g.opacity.value=p.opacity):p.isShaderMaterial&&(p.uniformsNeedUpdate=!1)}function r(g,p){g.opacity.value=p.opacity,p.color&&g.diffuse.value.copy(p.color),p.emissive&&g.emissive.value.copy(p.emissive).multiplyScalar(p.emissiveIntensity),p.map&&(g.map.value=p.map,t(p.map,g.mapTransform)),p.alphaMap&&(g.alphaMap.value=p.alphaMap,t(p.alphaMap,g.alphaMapTransform)),p.bumpMap&&(g.bumpMap.value=p.bumpMap,t(p.bumpMap,g.bumpMapTransform),g.bumpScale.value=p.bumpScale,p.side===mn&&(g.bumpScale.value*=-1)),p.normalMap&&(g.normalMap.value=p.normalMap,t(p.normalMap,g.normalMapTransform),g.normalScale.value.copy(p.normalScale),p.side===mn&&g.normalScale.value.negate()),p.displacementMap&&(g.displacementMap.value=p.displacementMap,t(p.displacementMap,g.displacementMapTransform),g.displacementScale.value=p.displacementScale,g.displacementBias.value=p.displacementBias),p.emissiveMap&&(g.emissiveMap.value=p.emissiveMap,t(p.emissiveMap,g.emissiveMapTransform)),p.specularMap&&(g.specularMap.value=p.specularMap,t(p.specularMap,g.specularMapTransform)),p.alphaTest>0&&(g.alphaTest.value=p.alphaTest);const x=e.get(p),y=x.envMap,v=x.envMapRotation;y&&(g.envMap.value=y,g.envMapRotation.value.setFromMatrix4(VM.makeRotationFromEuler(v)).transpose(),y.isCubeTexture&&y.isRenderTargetTexture===!1&&g.envMapRotation.value.premultiply(z0),g.reflectivity.value=p.reflectivity,g.ior.value=p.ior,g.refractionRatio.value=p.refractionRatio),p.lightMap&&(g.lightMap.value=p.lightMap,g.lightMapIntensity.value=p.lightMapIntensity,t(p.lightMap,g.lightMapTransform)),p.aoMap&&(g.aoMap.value=p.aoMap,g.aoMapIntensity.value=p.aoMapIntensity,t(p.aoMap,g.aoMapTransform))}function a(g,p){g.diffuse.value.copy(p.color),g.opacity.value=p.opacity,p.map&&(g.map.value=p.map,t(p.map,g.mapTransform))}function o(g,p){g.dashSize.value=p.dashSize,g.totalSize.value=p.dashSize+p.gapSize,g.scale.value=p.scale}function l(g,p,x,y){g.diffuse.value.copy(p.color),g.opacity.value=p.opacity,g.size.value=p.size*x,g.scale.value=y*.5,p.map&&(g.map.value=p.map,t(p.map,g.uvTransform)),p.alphaMap&&(g.alphaMap.value=p.alphaMap,t(p.alphaMap,g.alphaMapTransform)),p.alphaTest>0&&(g.alphaTest.value=p.alphaTest)}function c(g,p){g.diffuse.value.copy(p.color),g.opacity.value=p.opacity,g.rotation.value=p.rotation,p.map&&(g.map.value=p.map,t(p.map,g.mapTransform)),p.alphaMap&&(g.alphaMap.value=p.alphaMap,t(p.alphaMap,g.alphaMapTransform)),p.alphaTest>0&&(g.alphaTest.value=p.alphaTest)}function h(g,p){g.specular.value.copy(p.specular),g.shininess.value=Math.max(p.shininess,1e-4)}function u(g,p){p.gradientMap&&(g.gradientMap.value=p.gradientMap)}function d(g,p){g.metalness.value=p.metalness,p.metalnessMap&&(g.metalnessMap.value=p.metalnessMap,t(p.metalnessMap,g.metalnessMapTransform)),g.roughness.value=p.roughness,p.roughnessMap&&(g.roughnessMap.value=p.roughnessMap,t(p.roughnessMap,g.roughnessMapTransform)),p.envMap&&(g.envMapIntensity.value=p.envMapIntensity)}function f(g,p,x){g.ior.value=p.ior,p.diffuseRoughness>0&&(g.diffuseRoughness.value=p.diffuseRoughness,p.diffuseRoughnessMap&&(g.diffuseRoughnessMap.value=p.diffuseRoughnessMap,t(p.diffuseRoughnessMap,g.diffuseRoughnessMapTransform))),p.sheen>0&&(g.sheenColor.value.copy(p.sheenColor).multiplyScalar(p.sheen),g.sheenRoughness.value=p.sheenRoughness,p.sheenColorMap&&(g.sheenColorMap.value=p.sheenColorMap,t(p.sheenColorMap,g.sheenColorMapTransform)),p.sheenRoughnessMap&&(g.sheenRoughnessMap.value=p.sheenRoughnessMap,t(p.sheenRoughnessMap,g.sheenRoughnessMapTransform))),p.clearcoat>0&&(g.clearcoat.value=p.clearcoat,g.clearcoatRoughness.value=p.clearcoatRoughness,p.clearcoatMap&&(g.clearcoatMap.value=p.clearcoatMap,t(p.clearcoatMap,g.clearcoatMapTransform)),p.clearcoatRoughnessMap&&(g.clearcoatRoughnessMap.value=p.clearcoatRoughnessMap,t(p.clearcoatRoughnessMap,g.clearcoatRoughnessMapTransform)),p.clearcoatNormalMap&&(g.clearcoatNormalMap.value=p.clearcoatNormalMap,t(p.clearcoatNormalMap,g.clearcoatNormalMapTransform),g.clearcoatNormalScale.value.copy(p.clearcoatNormalScale),p.side===mn&&g.clearcoatNormalScale.value.negate())),p.dispersion>0&&(g.dispersion.value=p.dispersion),p.retroreflectivity>0&&(g.retroreflectivity.value=p.retroreflectivity),p.iridescence>0&&(g.iridescence.value=p.iridescence,g.iridescenceIOR.value=p.iridescenceIOR,g.iridescenceThicknessMinimum.value=p.iridescenceThicknessMinimum,g.iridescenceThicknessMaximum.value=p.iridescenceThicknessMaximum,p.iridescenceMap&&(g.iridescenceMap.value=p.iridescenceMap,t(p.iridescenceMap,g.iridescenceMapTransform)),p.iridescenceThicknessMap&&(g.iridescenceThicknessMap.value=p.iridescenceThicknessMap,t(p.iridescenceThicknessMap,g.iridescenceThicknessMapTransform))),p.transmission>0&&(g.transmission.value=p.transmission,g.transmissionSamplerMap.value=x.texture,g.transmissionSamplerSize.value.set(x.width,x.height),p.transmissionMap&&(g.transmissionMap.value=p.transmissionMap,t(p.transmissionMap,g.transmissionMapTransform)),g.thickness.value=p.thickness,p.thicknessMap&&(g.thicknessMap.value=p.thicknessMap,t(p.thicknessMap,g.thicknessMapTransform)),g.attenuationDistance.value=p.attenuationDistance,g.attenuationColor.value.copy(p.attenuationColor)),p.anisotropy>0&&(g.anisotropyVector.value.set(p.anisotropy*Math.cos(p.anisotropyRotation),p.anisotropy*Math.sin(p.anisotropyRotation)),p.anisotropyMap&&(g.anisotropyMap.value=p.anisotropyMap,t(p.anisotropyMap,g.anisotropyMapTransform))),g.specularIntensity.value=p.specularIntensity,g.specularColor.value.copy(p.specularColor),p.specularColorMap&&(g.specularColorMap.value=p.specularColorMap,t(p.specularColorMap,g.specularColorMapTransform)),p.specularIntensityMap&&(g.specularIntensityMap.value=p.specularIntensityMap,t(p.specularIntensityMap,g.specularIntensityMapTransform))}function m(g,p){p.matcap&&(g.matcap.value=p.matcap)}function b(g,p){const x=e.get(p).light;g.referencePosition.value.setFromMatrixPosition(x.matrixWorld),g.nearDistance.value=x.shadow.camera.near,g.farDistance.value=x.shadow.camera.far}return{refreshFogUniforms:n,refreshMaterialUniforms:s}}function qM(i,e,t,n){let s={},r={};function a(x,y){const v=y.program;n.uniformBlockBinding(x,v,s[x.id])}function o(x,y){let v=s[x.id];v===void 0&&(m(x),v=l(x),s[x.id]=v,x.addEventListener("dispose",g));const M=y.program;n.updateUBOMapping(x,M);const w=e.render.frame;r[x.id]!==w&&(c(x),r[x.id]=w)}function l(x){const y=i.createBuffer(),v=x.__size,M=x.usage;return i.bindBuffer(i.UNIFORM_BUFFER,y),i.bufferData(i.UNIFORM_BUFFER,v,M),i.bindBuffer(i.UNIFORM_BUFFER,null),y}function c(x){const y=s[x.id],v=x.uniforms,M=x.__cache;i.bindBuffer(i.UNIFORM_BUFFER,y);for(let w=0,_=v.length;w<_;w++){const S=v[w];if(Array.isArray(S))for(let L=0,A=S.length;L<A;L++)h(S[L],w,L,M);else h(S,w,0,M)}i.bindBuffer(i.UNIFORM_BUFFER,null)}function h(x,y,v,M){if(d(x,y,v,M)===!0){const w=x.__offset,_=x.value;if(Array.isArray(_)){let S=0;for(let L=0;L<_.length;L++){const A=_[L],R=b(A,!0);u(A,x.__data,S),S+=R.storage/Float32Array.BYTES_PER_ELEMENT}}else u(_,x.__data,0);i.bufferSubData(i.UNIFORM_BUFFER,w,x.__data)}}function u(x,y,v){typeof x=="number"||typeof x=="boolean"?y[v]=x:x.isMatrix3?(y[v]=x.elements[0],y[v+1]=x.elements[1],y[v+2]=x.elements[2],y[v+3]=0,y[v+4]=x.elements[3],y[v+5]=x.elements[4],y[v+6]=x.elements[5],y[v+7]=0,y[v+8]=x.elements[6],y[v+9]=x.elements[7],y[v+10]=x.elements[8],y[v+11]=0):ArrayBuffer.isView(x)?y.set(x.subarray(0,y.length-v),v):x.toArray(y,v)}function d(x,y,v,M){const w=x.value,_=y+"_"+v;if(Array.isArray(w)){M[_]===void 0&&(M[_]=[]);const S=M[_];let L=!1;for(let A=0;A<w.length;A++)f(w[A],S,A)===!0&&(L=!0);return L}return f(w,M,_)}function f(x,y,v){if(y[v]===void 0)return typeof x=="number"||typeof x=="boolean"?y[v]=x:ArrayBuffer.isView(x)?y[v]=x.slice():y[v]=x.clone(),!0;{const M=y[v];if(typeof x=="number"||typeof x=="boolean"){if(M!==x)return y[v]=x,!0}else{if(ArrayBuffer.isView(x))return!0;if(M.equals(x)===!1)return M.copy(x),!0}}return!1}function m(x){const y=x.uniforms;let v=0;const M=16;for(let _=0,S=y.length;_<S;_++){const L=Array.isArray(y[_])?y[_]:[y[_]];for(let A=0,R=L.length;A<R;A++){const N=L[A],I=Array.isArray(N.value)?N.value:[N.value],C=Array.isArray(y[_])||Array.isArray(N.value);let U=v;for(let H=0,J=I.length;H<J;H++){const G=I[H],j=b(G,C),Y=v%M,pe=Y%j.boundary,he=Y+pe;v+=pe,he!==0&&M-he<j.storage&&(v+=M-he),H===0&&(U=v),v+=j.storage}const B=N.type==="int"?Int32Array:N.type==="uint"?Uint32Array:Float32Array;N.__data=new B((v-U)/Float32Array.BYTES_PER_ELEMENT),N.__offset=U}}const w=v%M;return w>0&&(v+=M-w),x.__size=v,x.__cache={},this}function b(x,y){const v={boundary:0,storage:0};return typeof x=="number"||typeof x=="boolean"?(v.boundary=4,v.storage=4):x.isVector2?(v.boundary=8,v.storage=8):x.isVector3||x.isColor?(v.boundary=16,v.storage=12):x.isVector4?(v.boundary=16,v.storage=16):x.isMatrix3?(v.boundary=16,v.storage=48):x.isMatrix4?(v.boundary=16,v.storage=64):x.isTexture?Ge("WebGLRenderer: Texture samplers can not be part of an uniforms group."):ArrayBuffer.isView(x)?(v.boundary=16,v.storage=x.byteLength):Ge("WebGLRenderer: Unsupported uniform value type.",x),y===!0&&(v.boundary=16,v.storage=Math.ceil(v.storage/16)*16),v}function g(x){const y=x.target;y.removeEventListener("dispose",g),i.deleteBuffer(s[y.id]),delete s[y.id],delete r[y.id]}function p(){for(const x in s)i.deleteBuffer(s[x]);s={},r={}}return{bind:a,update:o,dispose:p}}const XM=new Uint16Array([12469,15057,12620,14925,13266,14620,13807,14376,14323,13990,14545,13625,14713,13328,14840,12882,14931,12528,14996,12233,15039,11829,15066,11525,15080,11295,15085,10976,15082,10705,15073,10495,13880,14564,13898,14542,13977,14430,14158,14124,14393,13732,14556,13410,14702,12996,14814,12596,14891,12291,14937,11834,14957,11489,14958,11194,14943,10803,14921,10506,14893,10278,14858,9960,14484,14039,14487,14025,14499,13941,14524,13740,14574,13468,14654,13106,14743,12678,14818,12344,14867,11893,14889,11509,14893,11180,14881,10751,14852,10428,14812,10128,14765,9754,14712,9466,14764,13480,14764,13475,14766,13440,14766,13347,14769,13070,14786,12713,14816,12387,14844,11957,14860,11549,14868,11215,14855,10751,14825,10403,14782,10044,14729,9651,14666,9352,14599,9029,14967,12835,14966,12831,14963,12804,14954,12723,14936,12564,14917,12347,14900,11958,14886,11569,14878,11247,14859,10765,14828,10401,14784,10011,14727,9600,14660,9289,14586,8893,14508,8533,15111,12234,15110,12234,15104,12216,15092,12156,15067,12010,15028,11776,14981,11500,14942,11205,14902,10752,14861,10393,14812,9991,14752,9570,14682,9252,14603,8808,14519,8445,14431,8145,15209,11449,15208,11451,15202,11451,15190,11438,15163,11384,15117,11274,15055,10979,14994,10648,14932,10343,14871,9936,14803,9532,14729,9218,14645,8742,14556,8381,14461,8020,14365,7603,15273,10603,15272,10607,15267,10619,15256,10631,15231,10614,15182,10535,15118,10389,15042,10167,14963,9787,14883,9447,14800,9115,14710,8665,14615,8318,14514,7911,14411,7507,14279,7198,15314,9675,15313,9683,15309,9712,15298,9759,15277,9797,15229,9773,15166,9668,15084,9487,14995,9274,14898,8910,14800,8539,14697,8234,14590,7790,14479,7409,14367,7067,14178,6621,15337,8619,15337,8631,15333,8677,15325,8769,15305,8871,15264,8940,15202,8909,15119,8775,15022,8565,14916,8328,14804,8009,14688,7614,14569,7287,14448,6888,14321,6483,14088,6171,15350,7402,15350,7419,15347,7480,15340,7613,15322,7804,15287,7973,15229,8057,15148,8012,15046,7846,14933,7611,14810,7357,14682,7069,14552,6656,14421,6316,14251,5948,14007,5528,15356,5942,15356,5977,15353,6119,15348,6294,15332,6551,15302,6824,15249,7044,15171,7122,15070,7050,14949,6861,14818,6611,14679,6349,14538,6067,14398,5651,14189,5311,13935,4958,15359,4123,15359,4153,15356,4296,15353,4646,15338,5160,15311,5508,15263,5829,15188,6042,15088,6094,14966,6001,14826,5796,14678,5543,14527,5287,14377,4985,14133,4586,13869,4257,15360,1563,15360,1642,15358,2076,15354,2636,15341,3350,15317,4019,15273,4429,15203,4732,15105,4911,14981,4932,14836,4818,14679,4621,14517,4386,14359,4156,14083,3795,13808,3437,15360,122,15360,137,15358,285,15355,636,15344,1274,15322,2177,15281,2765,15215,3223,15120,3451,14995,3569,14846,3567,14681,3466,14511,3305,14344,3121,14037,2800,13753,2467,15360,0,15360,1,15359,21,15355,89,15346,253,15325,479,15287,796,15225,1148,15133,1492,15008,1749,14856,1882,14685,1886,14506,1783,14324,1608,13996,1398,13702,1183]);let di=null;function jM(){return di===null&&(di=new Bs(XM,16,16,ks,$t),di.name="DFG_LUT",di.minFilter=Bt,di.magFilter=Bt,di.wrapS=On,di.wrapT=On,di.generateMipmaps=!1,di.needsUpdate=!0),di}class KM{constructor(e={}){const{canvas:t=Bb(),context:n=null,depth:s=!0,stencil:r=!1,alpha:a=!1,antialias:o=!1,premultipliedAlpha:l=!0,preserveDrawingBuffer:c=!1,powerPreference:h="default",failIfMajorPerformanceCaveat:u=!1,reversedDepthBuffer:d=!1,outputBufferType:f=En}=e;this.isWebGLRenderer=!0;let m;if(n!==null){if(typeof WebGLRenderingContext<"u"&&n instanceof WebGLRenderingContext)throw new Error("THREE.WebGLRenderer: WebGL 1 is not supported since r163.");m=n.getContextAttributes().alpha}else m=a;const b=f,g=new Set([zu,Bu,ku]),p=new Set([En,wi,Ba,Os,Fu,Uu]),x=new Uint32Array(4),y=new Int32Array(4),v={textures:[],min:[],max:[],resolution:[]};let M=null,w=null;const _=[],S=[];let L=null;this.domElement=t,this.debug={checkShaderErrors:!0,diagnostics:{keywords:!1},onShaderError:null},this.autoClear=!0,this.autoClearColor=!0,this.autoClearDepth=!0,this.autoClearStencil=!0,this.sortObjects=!0,this.clippingPlanes=[],this.localClippingEnabled=!1,this.toneMapping=Ki,this.toneMappingExposure=1,this.transmissionResolutionScale=1;const A=this;let R=!1,N=null,I=null,C=null,U=null;this._outputColorSpace=Ot;let B=0,H=0,J=null,G=-1,j=null;const Y=new Lt,pe=new Lt;let he=null;const V=new Be(0);let ce=0,Me=t.width,Re=t.height,de=1,me=null,te=null;const se=new Lt(0,0,Me,Re),le=new Lt(0,0,Me,Re);let De=!1;const $=new Xa,ae=new $u;let oe=!1,_e=!1;const ue=new Ye,je=new D,Ie=new Lt,Ze={background:null,fog:null,environment:null,overrideMaterial:null,isScene:!0};let tt=!1;function lt(){return J===null?de:1}let O=n;function mt(E,k){return t.getContext(E,k)}let Je,gt,ye,At,ze,Xe,P,T,W,fe,ie,be,Se,Z,ee,ve,F,ne,Q,Te,xe,we,Ve;try{const E={alpha:!0,depth:s,stencil:r,antialias:o,premultipliedAlpha:l,preserveDrawingBuffer:c,powerPreference:h,failIfMajorPerformanceCaveat:u};if("setAttribute"in t&&t.setAttribute("data-engine",`three.js r${Nu}`),t.addEventListener("webglcontextlost",qe,!1),t.addEventListener("webglcontextrestored",st,!1),t.addEventListener("webglcontextcreationerror",Ce,!1),O===null){const k="webgl2";if(O=mt(k,E),O===null)throw mt(k)?new Error("THREE.WebGLRenderer: Error creating WebGL context with your selected attributes."):new Error("THREE.WebGLRenderer: Error creating WebGL context.")}rt()}catch(E){throw t.removeEventListener("webglcontextlost",qe,!1),t.removeEventListener("webglcontextrestored",st,!1),t.removeEventListener("webglcontextcreationerror",Ce,!1),Ke("WebGLRenderer: "+E.message),E}function rt(){Je=new JS(O),Je.init(),xe=new kM(O,Je),gt=new zS(O,Je,e,xe),ye=new UM(O,Je),gt.reversedDepthBuffer&&d&&ye.buffers.depth.setReversed(!0),I=O.createFramebuffer(),C=O.createFramebuffer(),U=O.createFramebuffer(),At=new e2(O),ze=new SM,Xe=new OM(O,Je,ye,ze,gt,xe,At),P=new YS(A),T=new nx(O),we=new kS(O,T),W=new ZS(O,T,At,we),fe=new n2(O,W,T,we,At),ne=new t2(O,gt,Xe),ee=new GS(ze),ie=new yM(A,P,Je,gt,we,ee),be=new WM(A,ze),Se=new wM,Z=new PM(Je),F=new OS(A,P,ye,fe,m,l),ve=new FM(A,fe,gt),Ve=new qM(O,At,gt,ye),Q=new BS(O,Je,At),Te=new QS(O,Je,At),At.programs=ie.programs,A.capabilities=gt,A.extensions=Je,A.properties=ze,A.renderLists=Se,A.shadowMap=ve,A.state=ye,A.info=At}b!==En&&(L=new s2(b,t.width,t.height,o,s,r));const ge=new HM(A,O);this.xr=ge,this.getContext=function(){return O},this.getContextAttributes=function(){return O.getContextAttributes()},this.forceContextLoss=function(){const E=Je.get("WEBGL_lose_context");E&&E.loseContext()},this.forceContextRestore=function(){const E=Je.get("WEBGL_lose_context");E&&E.restoreContext()},this.getPixelRatio=function(){return de},this.setPixelRatio=function(E){E!==void 0&&(de=E,this.setSize(Me,Re,!1))},this.getSize=function(E){return E.set(Me,Re)},this.setSize=function(E,k,K=!0){if(ge.isPresenting){Ge("WebGLRenderer: Can't change size while VR device is presenting.");return}Me=E,Re=k,t.width=Math.floor(E*de),t.height=Math.floor(k*de),K===!0&&(t.style.width=E+"px",t.style.height=k+"px"),L!==null&&L.setSize(t.width,t.height),this.setViewport(0,0,E,k)},this.getDrawingBufferSize=function(E){return E.set(Me*de,Re*de).floor()},this.setDrawingBufferSize=function(E,k,K){Me=E,Re=k,de=K,t.width=Math.floor(E*K),t.height=Math.floor(k*K),this.setViewport(0,0,E,k)},this.setEffects=function(E){if(b===En){Ke("WebGLRenderer: setEffects() requires outputBufferType set to HalfFloatType or FloatType.");return}if(E){for(let k=0;k<E.length;k++)if(E[k].isOutputPass===!0){Ge("WebGLRenderer: OutputPass is not needed in setEffects(). Tone mapping and color space conversion are applied automatically.");break}}L.setEffects(E||[])},this.getCurrentViewport=function(E){return E.copy(Y)},this.getViewport=function(E){return E.copy(se)},this.setViewport=function(E,k,K,q){E.isVector4?se.set(E.x,E.y,E.z,E.w):se.set(E,k,K,q),ye.viewport(Y.copy(se).multiplyScalar(lt()).round())},this.getScissor=function(E){return E.copy(le)},this.setScissor=function(E,k,K,q){E.isVector4?le.set(E.x,E.y,E.z,E.w):le.set(E,k,K,q),ye.scissor(pe.copy(le).multiplyScalar(lt()).round())},this.getScissorTest=function(){return De},this.setScissorTest=function(E){ye.setScissorTest(De=E)},this.setOpaqueSort=function(E){me=E},this.setTransparentSort=function(E){te=E},this.getClearColor=function(E){return E.copy(F.getClearColor())},this.setClearColor=function(){F.setClearColor(...arguments)},this.getClearAlpha=function(){return F.getClearAlpha()},this.setClearAlpha=function(){F.setClearAlpha(...arguments)},this.clear=function(E=!0,k=!0,K=!0){let q=0;if(E){let X=!1;if(J!==null){const Ae=J.texture.format;X=g.has(Ae)}if(X){const Ae=J.texture.type,Fe=p.has(Ae),Ee=F.getClearColor(),Le=F.getClearAlpha(),ke=Ee.r,Qe=Ee.g,dt=Ee.b;Fe?(x[0]=ke,x[1]=Qe,x[2]=dt,x[3]=Le,O.clearBufferuiv(O.COLOR,0,x)):(y[0]=ke,y[1]=Qe,y[2]=dt,y[3]=Le,O.clearBufferiv(O.COLOR,0,y))}else q|=O.COLOR_BUFFER_BIT}k&&(q|=O.DEPTH_BUFFER_BIT,this.state.buffers.depth.setMask(!0)),K&&(q|=O.STENCIL_BUFFER_BIT,this.state.buffers.stencil.setMask(4294967295)),q!==0&&O.clear(q)},this.clearColor=function(){this.clear(!0,!1,!1)},this.clearDepth=function(){this.clear(!1,!0,!1)},this.clearStencil=function(){this.clear(!1,!1,!0)},this.setNodesHandler=function(E){E.setRenderer(this),N=E},this.dispose=function(){t.removeEventListener("webglcontextlost",qe,!1),t.removeEventListener("webglcontextrestored",st,!1),t.removeEventListener("webglcontextcreationerror",Ce,!1),F.dispose(),Se.dispose(),Z.dispose(),Xe.dispose(),ze.dispose(),P.dispose(),fe.dispose(),W.dispose(),we.dispose(),Ve.dispose(),ie.dispose(),ge.dispose(),ge.removeEventListener("sessionstart",wd),ge.removeEventListener("sessionend",Td),ms.stop()};function qe(E){E.preventDefault(),wl("WebGLRenderer: Context Lost."),R=!0}function st(){wl("WebGLRenderer: Context Restored."),R=!1;const E=At.autoReset,k=ve.enabled,K=ve.autoUpdate,q=ve.needsUpdate,X=ve.type;rt(),At.autoReset=E,ve.enabled=k,ve.autoUpdate=K,ve.needsUpdate=q,ve.type=X}function Ce(E){Ke("WebGLRenderer: A WebGL context could not be created. Reason: ",E.statusMessage)}function wt(E){const k=E.target;k.removeEventListener("dispose",wt),Zt(k)}function Zt(E){Yi(E),ze.remove(E)}function Yi(E){const k=ze.get(E).programs;k!==void 0&&(k.forEach(function(K){ie.releaseProgram(K)}),E.isShaderMaterial&&ie.releaseShaderCache(E))}this.renderBufferDirect=function(E,k,K,q,X,Ae){k===null&&(k=Ze);const Fe=X.isMesh&&X.matrixWorld.determinantAffine()<0,Ee=Cg(E,k,K,q,X);ye.setMaterial(q,Fe);let Le=K.index,ke=1;if(q.wireframe===!0){if(Le=W.getWireframeAttribute(K),Le===void 0)return;ke=2}const Qe=K.drawRange,dt=K.attributes.position;let Ue=Qe.start*ke,ft=(Qe.start+Qe.count)*ke;Ae!==null&&(Ue=Math.max(Ue,Ae.start*ke),ft=Math.min(ft,(Ae.start+Ae.count)*ke)),Le!==null?(Ue=Math.max(Ue,0),ft=Math.min(ft,Le.count)):dt!=null&&(Ue=Math.max(Ue,0),ft=Math.min(ft,dt.count));const Ht=ft-Ue;if(Ht<0||Ht===1/0)return;we.setup(X,q,Ee,K,Le);let Pt,Rt=Q;if(Le!==null&&(Pt=T.get(Le),Rt=Te,Rt.setIndex(Pt)),X.isMesh)q.wireframe===!0?(ye.setLineWidth(q.wireframeLinewidth*lt()),Rt.setMode(O.LINES)):Rt.setMode(O.TRIANGLES);else if(X.isLine){let ln=q.linewidth;ln===void 0&&(ln=1),ye.setLineWidth(ln*lt()),X.isLineSegments?Rt.setMode(O.LINES):X.isLineLoop?Rt.setMode(O.LINE_LOOP):Rt.setMode(O.LINE_STRIP)}else X.isPoints?Rt.setMode(O.POINTS):X.isSprite&&Rt.setMode(O.TRIANGLES);if(X.isBatchedMesh)if(Je.get("WEBGL_multi_draw"))Rt.renderMultiDraw(X._multiDrawStarts,X._multiDrawCounts,X._multiDrawCount);else{const ln=X._multiDrawStarts,Oe=X._multiDrawCounts,gn=X._multiDrawCount,yt=Le?T.get(Le).bytesPerElement:1,gs=ze.get(q).currentProgram.getUniforms();for(let cn=0;cn<gn;cn++)gs.setValue(O,"_gl_DrawID",cn),Rt.render(ln[cn]/yt,Oe[cn])}else if(X.isInstancedMesh)Rt.renderInstances(Ue,Ht,X.count);else if(K.isInstancedBufferGeometry){const ln=K._maxInstanceCount!==void 0?K._maxInstanceCount:1/0,Oe=Math.min(K.instanceCount,ln);Rt.renderInstances(Ue,Ht,Oe)}else Rt.render(Ue,Ht)};function Md(E,k,K,q){N!==null&&E.isNodeMaterial&&N.setObject(q,E),oe===!0&&ee.setState(E,K,!1),E.transparent===!0&&E.side===Un&&E.forceSinglePass===!1?(E.side=mn,E.needsUpdate=!0,qr(E,k,q),E.side=hs,E.needsUpdate=!0,qr(E,k,q),E.side=Un):qr(E,k,q)}this.compile=function(E,k,K=null){K===null&&(K=E),N!==null&&N.renderStart(E,k,K),w=Z.get(K),w.init(k),S.push(w),K.traverseVisible(function(X){X.isLight&&X.layers.test(k.layers)&&(w.pushLight(X),X.castShadow&&w.pushShadow(X))}),E!==K&&E.traverseVisible(function(X){X.isLight&&X.layers.test(k.layers)&&(w.pushLight(X),X.castShadow&&w.pushShadow(X))}),w.setupLights(),N!==null&&N.updateLights(w.state.lightsArray),_e=this.localClippingEnabled,oe=ee.init(this.clippingPlanes,_e),oe===!0&&ee.setGlobalState(this.clippingPlanes,k),N!==null&&ve.render(w.state.shadowsArray,K,k);const q=new Set;return E.traverse(function(X){if(!(X.isMesh||X.isPoints||X.isLine||X.isSprite))return;const Ae=X.material;if(Ae)if(Array.isArray(Ae))for(let Fe=0;Fe<Ae.length;Fe++){const Ee=Ae[Fe];Md(Ee,K,k,X),q.add(Ee)}else Md(Ae,K,k,X),q.add(Ae)}),w=S.pop(),N!==null&&N.renderEnd(),q},this.compileAsync=function(E,k,K=null){const q=this.compile(E,k,K);return new Promise(X=>{function Ae(){if(q.forEach(function(Fe){const Le=ze.get(Fe).currentProgram;(Le===void 0||Le.isReady())&&q.delete(Fe)}),q.size===0){X(E);return}setTimeout(Ae,10)}Je.get("KHR_parallel_shader_compile")!==null?Ae():setTimeout(Ae,10)})};let Ql=null;function Ag(E){Ql&&Ql(E)}function wd(){ms.stop()}function Td(){ms.start()}const ms=new P0;ms.setAnimationLoop(Ag),typeof self<"u"&&ms.setContext(self),this.setAnimationLoop=function(E){Ql=E,ge.setAnimationLoop(E),E===null?ms.stop():ms.start()},ge.addEventListener("sessionstart",wd),ge.addEventListener("sessionend",Td),this.render=function(E,k){if(k!==void 0&&k.isCamera!==!0){Ke("WebGLRenderer.render: camera is not an instance of THREE.Camera.");return}if(R===!0)return;N!==null&&N.renderStart(E,k);const K=ge.enabled===!0&&ge.isPresenting===!0,q=L!==null&&(J===null||K)&&L.begin(A,J);if(E.matrixWorldAutoUpdate===!0&&E.updateMatrixWorld(),k.parent===null&&k.matrixWorldAutoUpdate===!0&&k.updateMatrixWorld(),ge.enabled===!0&&ge.isPresenting===!0&&(L===null||L.isCompositing()===!1)&&(ge.cameraAutoUpdate===!0&&ge.updateCamera(k),k=ge.getCamera()),E.isScene===!0&&E.onBeforeRender(A,E,k,J),w=Z.get(E,S.length),w.init(k),w.state.textureUnits=Xe.getTextureUnits(),S.push(w),ue.multiplyMatrices(k.projectionMatrix,k.matrixWorldInverse),k.isArrayCamera?ae.setFromArrayCamera(k):$.setFromProjectionMatrix(ue,ai,k.reversedDepth),_e=this.localClippingEnabled,oe=ee.init(this.clippingPlanes,_e),M=Se.get(E,_.length),M.init(),_.push(M),this.info.render.frame++,ge.enabled===!0&&ge.isPresenting===!0){const Fe=A.xr.getDepthSensingMesh();Fe!==null&&ec(Fe,k,-1/0,A.sortObjects)}ec(E,k,0,A.sortObjects),M.finish(),N!==null&&N.updateLights(w.state.lightsArray),A.sortObjects===!0&&M.sort(me,te),tt=ge.enabled===!1||ge.isPresenting===!1||ge.hasDepthSensing()===!1,tt&&F.addToRenderList(M,E),this.info.autoReset===!0&&this.info.reset(),oe===!0&&ee.beginShadows();const X=w.state.shadowsArray;if(ve.render(X,E,k),oe===!0&&ee.endShadows(),(q&&L.hasRenderPass())===!1){const Fe=M.opaque,Ee=M.transmissive;if(w.setupLights(),k.isArrayCamera){const Le=k.cameras;if(Ee.length>0)for(let ke=0,Qe=Le.length;ke<Qe;ke++){const dt=Le[ke];Ad(Fe,Ee,E,dt)}tt&&F.render(E);for(let ke=0,Qe=Le.length;ke<Qe;ke++){const dt=Le[ke];Ed(M,E,dt,dt.viewport)}}else Ee.length>0&&Ad(Fe,Ee,E,k),tt&&F.render(E),Ed(M,E,k)}J!==null&&H===0&&(Xe.updateMultisampleRenderTarget(J),Xe.updateRenderTargetMipmap(J)),q&&L.end(A),E.isScene===!0&&E.onAfterRender(A,E,k),we.resetDefaultState(),G=-1,j=null,S.pop(),S.length>0?(w=S[S.length-1],Xe.setTextureUnits(w.state.textureUnits),oe===!0&&ee.setGlobalState(A.clippingPlanes,w.state.camera)):w=null,_.pop(),_.length>0?M=_[_.length-1]:M=null,N!==null&&N.renderEnd()};function ec(E,k,K,q){if(E.visible===!1)return;if(E.layers.test(k.layers)){if(E.isGroup)K=E.renderOrder;else if(E.isLOD)E.autoUpdate===!0&&E.update(k);else if(E.isLight)w.pushLight(E),E.castShadow&&w.pushShadow(E);else if(E.isSprite){const Fe=k.isArrayCamera?ae:$;if(!E.frustumCulled||E.intersectsFrustum(Fe)){q&&Ie.setFromMatrixPosition(E.matrixWorld).applyMatrix4(ue);const Ee=fe.update(E),Le=E.material;Le.visible&&M.push(E,Ee,Le,K,Ie.z,null,k)}}else if(E.isMesh||E.isLine||E.isPoints){const Fe=k.isArrayCamera?ae:$;if(!E.frustumCulled||E.intersectsFrustum(Fe)){const Ee=fe.update(E),Le=E.material;if(q&&(E.boundingSphere!==void 0?(E.boundingSphere===null&&E.computeBoundingSphere(),Ie.copy(E.boundingSphere.center)):(Ee.boundingSphere===null&&Ee.computeBoundingSphere(),Ie.copy(Ee.boundingSphere.center)),Ie.applyMatrix4(E.matrixWorld).applyMatrix4(ue)),Array.isArray(Le)){const ke=Ee.groups;for(let Qe=0,dt=ke.length;Qe<dt;Qe++){const Ue=ke[Qe],ft=Le[Ue.materialIndex];ft&&ft.visible&&M.push(E,Ee,ft,K,Ie.z,Ue,k)}}else Le.visible&&M.push(E,Ee,Le,K,Ie.z,null,k)}}}const Ae=E.children;for(let Fe=0,Ee=Ae.length;Fe<Ee;Fe++)ec(Ae[Fe],k,K,q)}function Ed(E,k,K,q){const{opaque:X,transmissive:Ae,transparent:Fe}=E;w.setupLightsView(K),oe===!0&&ee.setGlobalState(A.clippingPlanes,K),q&&ye.viewport(Y.copy(q)),X.length>0&&ao(X,k,K),Ae.length>0&&ao(Ae,k,K),Fe.length>0&&ao(Fe,k,K),ye.buffers.depth.setTest(!0),ye.buffers.depth.setMask(!0),ye.buffers.color.setMask(!0),ye.setPolygonOffset(!1)}function Ad(E,k,K,q){if((K.isScene===!0?K.overrideMaterial:null)!==null)return;if(w.state.transmissionRenderTarget[q.id]===void 0){const Ue=Je.has("EXT_color_buffer_half_float")||Je.has("EXT_color_buffer_float");w.state.transmissionRenderTarget[q.id]=new yn(1,1,{generateMipmaps:!0,type:Ue?$t:En,minFilter:ri,samples:Math.max(4,gt.samples),stencilBuffer:r,resolveDepthBuffer:!1,resolveStencilBuffer:!1,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,colorSpace:ut.workingColorSpace})}const Ae=w.state.transmissionRenderTarget[q.id],Fe=q.viewport||Y;Ae.setSize(Fe.z*A.transmissionResolutionScale,Fe.w*A.transmissionResolutionScale);const Ee=A.getRenderTarget(),Le=A.getActiveCubeFace(),ke=A.getActiveMipmapLevel();A.setRenderTarget(Ae),A.getClearColor(V),ce=A.getClearAlpha(),ce<1&&A.setClearColor(16777215,.5),A.clear(),tt&&F.render(K);const Qe=A.toneMapping;A.toneMapping=Ki;const dt=q.viewport;if(q.viewport!==void 0&&(q.viewport=void 0),w.setupLightsView(q),oe===!0&&ee.setGlobalState(A.clippingPlanes,q),ao(E,K,q),Xe.updateMultisampleRenderTarget(Ae),Xe.updateRenderTargetMipmap(Ae),Je.has("WEBGL_multisampled_render_to_texture")===!1){let Ue=!1;for(let ft=0,Ht=k.length;ft<Ht;ft++){const Pt=k[ft],{object:Rt,geometry:ln,material:Oe,group:gn}=Pt;if(Oe.side===Un&&Rt.layers.test(q.layers)){const yt=Oe.side;Oe.side=mn,Oe.needsUpdate=!0,Rd(Rt,K,q,ln,Oe,gn),Oe.side=yt,Oe.needsUpdate=!0,Ue=!0}}Ue===!0&&(Xe.updateMultisampleRenderTarget(Ae),Xe.updateRenderTargetMipmap(Ae))}A.setRenderTarget(Ee,Le,ke),A.setClearColor(V,ce),dt!==void 0&&(q.viewport=dt),A.toneMapping=Qe}function ao(E,k,K){const q=k.isScene===!0?k.overrideMaterial:null;for(let X=0,Ae=E.length;X<Ae;X++){const Fe=E[X],{object:Ee,geometry:Le,group:ke}=Fe;let Qe=Fe.material;Qe.allowOverride===!0&&q!==null&&(Qe=q),Ee.layers.test(K.layers)&&Rd(Ee,k,K,Le,Qe,ke)}}function Rd(E,k,K,q,X,Ae){N!==null&&X.isNodeMaterial&&N.setObject(E,X),E.onBeforeRender(A,k,K,q,X,Ae),E.modelViewMatrix.multiplyMatrices(K.matrixWorldInverse,E.matrixWorld),E.normalMatrix.getNormalMatrix(E.modelViewMatrix),X.onBeforeRender(A,k,K,q,E,Ae),X.transparent===!0&&X.side===Un&&X.forceSinglePass===!1?(X.side=mn,X.needsUpdate=!0,A.renderBufferDirect(K,k,q,X,E,Ae),X.side=hs,X.needsUpdate=!0,A.renderBufferDirect(K,k,q,X,E,Ae),X.side=Un):A.renderBufferDirect(K,k,q,X,E,Ae),E.onAfterRender(A,k,K,q,X,Ae)}function Cd(E){let k=0;for(const K of E)K.texture!==null&&k++;return k}function qr(E,k,K){k.isScene!==!0&&(k=Ze);const q=ze.get(E),X=w.state.lights,Ae=w.state.shadowsArray,Fe=X.state.version,Ee=ie.getParameters(E,X.state,Ae,k,K,w.state.lightProbeGridArray),Le=ie.getProgramCacheKey(Ee);let ke=q.programs;q.environment=E.isMeshStandardMaterial||E.isMeshLambertMaterial||E.isMeshPhongMaterial?k.environment:null,q.fog=k.fog;const Qe=E.isMeshStandardMaterial||E.isMeshLambertMaterial&&!E.envMap||E.isMeshPhongMaterial&&!E.envMap;q.envMap=P.get(E.envMap||q.environment,Qe),q.envMapRotation=q.environment!==null&&E.envMap===null?k.environmentRotation:E.envMapRotation,ke===void 0&&(E.addEventListener("dispose",wt),ke=new Map,q.programs=ke,q.programVariants=new Map);let dt=ke.get(Le);if(dt!==void 0){if(q.currentProgram===dt&&q.lightsStateVersion===Fe)return Ld(E,Ee),dt}else Ee.uniforms=ie.getUniforms(E),N!==null&&E.isNodeMaterial&&N.build(E,K,Ee),E.onBeforeCompile(Ee,A),dt=ie.acquireProgram(Ee,Le),ke.set(Le,dt),q.uniforms=Ee.uniforms;const Ue=q.uniforms;return(!E.isShaderMaterial&&!E.isRawShaderMaterial||E.clipping===!0)&&(Ue.clippingPlanes=ee.uniform),Ld(E,Ee),q.needsLights=Lg(E),q.lightsStateVersion=Fe,q.needsLights&&(Ue.ambientLightColor.value=X.state.ambient,Ue.lightProbe.value=X.state.probe,Ue.sunLights.value=X.state.sun,Ue.sunLightShadows.value=X.state.sunShadow,Ue.directionalLights.value=X.state.directional,Ue.directionalLightShadows.value=X.state.directionalShadow,Ue.spotLights.value=X.state.spot,Ue.spotLightShadows.value=X.state.spotShadow,Ue.rectAreaLights.value=X.state.rectArea,Ue.ltc_1.value=X.state.rectAreaLTC1,Ue.ltc_2.value=X.state.rectAreaLTC2,Ue.pointLights.value=X.state.point,Ue.pointLightShadows.value=X.state.pointShadow,Ue.hemisphereLights.value=X.state.hemi,Ue.sunShadowMatrix.value=X.state.sunShadowMatrix,Ue.sunShadowCascade.value=X.state.sunShadowCascade,Ue.directionalShadowMatrix.value=X.state.directionalShadowMatrix,Ue.spotLightMatrix.value=X.state.spotLightMatrix,Ue.spotLightMap.value=X.state.spotLightMap,Ue.pointShadowMatrix.value=X.state.pointShadowMatrix),q.numLightProbeGrids=Cd(w.state.lightProbeGridArray),q.currentProgram=dt,q.uniformsList=null,dt}function Rg(E,k,K,q,X){const Ae=ze.get(E),Fe=Ae.currentProgram.id+","+q+","+X;let Ee=Ae.programVariants.get(Fe);return Ee===void 0?(Ee=qr(E,k,K),Ae.programVariants.set(Fe,Ee)):(Ae.currentProgram=Ee,Ae.uniformsList=null,Ae.outputColorSpace=q,Ae.toneMapping=X),Ee}function Pd(E){if(E.uniformsList===null){const k=E.currentProgram.getUniforms();E.uniformsList=cl.seqWithValue(k.seq,E.uniforms)}return E.uniformsList}function Ld(E,k){const K=ze.get(E);K.outputColorSpace=k.outputColorSpace,K.batching=k.batching,K.batchingColor=k.batchingColor,K.instancing=k.instancing,K.instancingColor=k.instancingColor,K.instancingMorph=k.instancingMorph,K.skinning=k.skinning,K.morphTargets=k.morphTargets,K.morphNormals=k.morphNormals,K.morphColors=k.morphColors,K.morphTargetsCount=k.morphTargetsCount,K.numClippingPlanes=k.numClippingPlanes,K.numIntersection=k.numClipIntersection,K.vertexAlphas=k.vertexAlphas,K.vertexTangents=k.vertexTangents,K.toneMapping=k.toneMapping}function Cg(E,k,K,q,X){k.isScene!==!0&&(k=Ze),Xe.resetTextureUnits();const Ae=k.fog,Fe=q.isMeshStandardMaterial||q.isMeshLambertMaterial||q.isMeshPhongMaterial?k.environment:null,Ee=J===null?A.outputColorSpace:J.isXRRenderTarget===!0?J.texture.colorSpace:ut.workingColorSpace,Le=q.isMeshStandardMaterial||q.isMeshLambertMaterial&&!q.envMap||q.isMeshPhongMaterial&&!q.envMap,ke=P.get(q.envMap||Fe,Le),Qe=q.vertexColors===!0&&!!K.attributes.color&&K.attributes.color.itemSize===4,dt=!!K.attributes.tangent&&(!!q.normalMap||q.anisotropy>0),Ue=!!K.morphAttributes.position,ft=!!K.morphAttributes.normal,Ht=!!K.morphAttributes.color;let Pt=Ki;q.toneMapped&&(J===null||J.isXRRenderTarget===!0)&&(Pt=A.toneMapping);const Rt=K.morphAttributes.position||K.morphAttributes.normal||K.morphAttributes.color,ln=Rt!==void 0?Rt.length:0,Oe=ze.get(q),gn=w.state.lights;if(oe===!0&&(_e===!0||E!==j)){const It=E===j&&q.id===G;ee.setState(q,E,It)}let yt=!1,gs=!1;q.version===Oe.__version?Oe.needsLights&&Oe.lightsStateVersion!==gn.state.version||X.isBatchedMesh&&Oe.batching===!1||!X.isBatchedMesh&&Oe.batching===!0||X.isBatchedMesh&&Oe.batchingColor===!0&&X._colorsTexture===null||X.isBatchedMesh&&Oe.batchingColor===!1&&X._colorsTexture!==null||X.isInstancedMesh&&Oe.instancing===!1||!X.isInstancedMesh&&Oe.instancing===!0||X.isSkinnedMesh&&Oe.skinning===!1||!X.isSkinnedMesh&&Oe.skinning===!0||X.isInstancedMesh&&Oe.instancingColor===!0&&X.instanceColor===null||X.isInstancedMesh&&Oe.instancingColor===!1&&X.instanceColor!==null||X.isInstancedMesh&&Oe.instancingMorph===!0&&X.morphTexture===null||X.isInstancedMesh&&Oe.instancingMorph===!1&&X.morphTexture!==null||Oe.envMap!==ke||q.fog===!0&&Oe.fog!==Ae||Oe.numClippingPlanes!==void 0&&(Oe.numClippingPlanes!==ee.numPlanes||Oe.numIntersection!==ee.numIntersection)||Oe.vertexAlphas!==Qe||Oe.vertexTangents!==dt||Oe.morphTargets!==Ue||Oe.morphNormals!==ft||Oe.morphColors!==Ht||Oe.morphTargetsCount!==ln||Oe.numLightProbeGrids!==Cd(w.state.lightProbeGridArray)?yt=!0:(Oe.outputColorSpace!==Ee||Oe.toneMapping!==Pt)&&(gs=!0):(yt=!0,Oe.__version=q.version);let cn=Oe.currentProgram;(yt===!0||gs===!0)&&(cn=gs===!0?Rg(q,k,X,Ee,Pt):qr(q,k,X),N&&q.isNodeMaterial&&N.onUpdateProgram(q,cn,Oe));let oo=!1,Ji=!1,bs=!1;const vt=cn.getUniforms(),an=Oe.uniforms;if(ye.useProgram(cn.program)&&(oo=!0,Ji=!0,bs=!0),q.id!==G&&(G=q.id,Ji=!0),oo||j!==E){ye.buffers.depth.getReversed()&&E.reversedDepth!==!0&&(E._reversedDepth=!0,E.updateProjectionMatrix()),vt.setValue(O,"projectionMatrix",E.projectionMatrix),vt.setValue(O,"viewMatrix",E.matrixWorldInverse);const Qt=vt.map.cameraPosition;Qt!==void 0&&Qt.setValue(O,je.setFromMatrixPosition(E.matrixWorld)),gt.logarithmicDepthBuffer&&vt.setValue(O,"logDepthBufFC",2/(Math.log(E.far+1)/Math.LN2)),(q.isMeshPhongMaterial||q.isMeshToonMaterial||q.isMeshLambertMaterial||q.isMeshBasicMaterial||q.isMeshStandardMaterial||q.isShaderMaterial)&&vt.setValue(O,"isOrthographic",E.isOrthographicCamera===!0),j!==E&&(j=E,Ji=!0,bs=!0)}if(Oe.needsLights&&(gn.state.sunShadowMap.length>0&&vt.setValue(O,"sunShadowMap",gn.state.sunShadowMap,Xe),gn.state.directionalShadowMap.length>0&&vt.setValue(O,"directionalShadowMap",gn.state.directionalShadowMap,Xe),gn.state.spotShadowMap.length>0&&vt.setValue(O,"spotShadowMap",gn.state.spotShadowMap,Xe),gn.state.pointShadowMap.length>0&&vt.setValue(O,"pointShadowMap",gn.state.pointShadowMap,Xe)),X.isSkinnedMesh){vt.setOptional(O,X,"bindMatrix"),vt.setOptional(O,X,"bindMatrixInverse");const It=X.skeleton;It&&(It.boneTexture===null&&It.computeBoneTexture(),vt.setValue(O,"boneTexture",It.boneTexture,Xe))}X.isBatchedMesh&&(vt.setOptional(O,X,"batchingTexture"),vt.setValue(O,"batchingTexture",X._matricesTexture,Xe),vt.setOptional(O,X,"batchingIdTexture"),vt.setValue(O,"batchingIdTexture",X._indirectTexture,Xe),vt.setOptional(O,X,"batchingColorTexture"),X._colorsTexture!==null&&vt.setValue(O,"batchingColorTexture",X._colorsTexture,Xe));const ei=K.morphAttributes;if((ei.position!==void 0||ei.normal!==void 0||ei.color!==void 0)&&ne.update(X,K,cn),(Ji||Oe.receiveShadow!==X.receiveShadow)&&(Oe.receiveShadow=X.receiveShadow,vt.setValue(O,"receiveShadow",X.receiveShadow)),(q.isMeshStandardMaterial||q.isMeshLambertMaterial||q.isMeshPhongMaterial)&&q.envMap===null&&k.environment!==null&&(an.envMapIntensity.value=k.environmentIntensity),an.dfgLUT!==void 0&&(an.dfgLUT.value=jM()),Ji){if(vt.setValue(O,"toneMappingExposure",A.toneMappingExposure),Oe.needsLights&&Pg(an,bs),Ae&&q.fog===!0&&be.refreshFogUniforms(an,Ae),be.refreshMaterialUniforms(an,q,de,Re,w.state.transmissionRenderTarget[E.id]),Oe.needsLights&&Oe.numLightProbeGrids>0){const It=v;let Qt=0;for(const Ai of w.state.lightProbeGridArray)Ai.texture!==null&&(It.textures[Qt]=Ai.texture,It.min[Qt]=Ai.boundingBox.min,It.max[Qt]=Ai.boundingBox.max,It.resolution[Qt]=Ai.resolution,Qt++);for(const Ai in It)It[Ai].length=Qt;an.probesSH.value=It.textures,an.probesMin.value=It.min,an.probesMax.value=It.max,an.probesResolution.value=It.resolution}cl.upload(O,Pd(Oe),an,Xe)}if(q.isShaderMaterial&&q.uniformsNeedUpdate===!0&&(cl.upload(O,Pd(Oe),an,Xe),q.uniformsNeedUpdate=!1),q.isSpriteMaterial&&vt.setValue(O,"center",X.center),vt.setValue(O,"modelViewMatrix",X.modelViewMatrix),vt.setValue(O,"normalMatrix",X.normalMatrix),vt.setValue(O,"modelMatrix",X.matrixWorld),q.uniformsGroups!==void 0){const It=q.uniformsGroups;for(let Qt=0,Ai=It.length;Qt<Ai;Qt++){const Nd=It[Qt];Ve.update(Nd,cn),Ve.bind(Nd,cn)}}return cn}function Pg(E,k){E.ambientLightColor.needsUpdate=k,E.lightProbe.needsUpdate=k,E.sunLights.needsUpdate=k,E.sunLightShadows.needsUpdate=k,E.directionalLights.needsUpdate=k,E.directionalLightShadows.needsUpdate=k,E.pointLights.needsUpdate=k,E.pointLightShadows.needsUpdate=k,E.spotLights.needsUpdate=k,E.spotLightShadows.needsUpdate=k,E.rectAreaLights.needsUpdate=k,E.hemisphereLights.needsUpdate=k}function Lg(E){return E.isMeshLambertMaterial||E.isMeshToonMaterial||E.isMeshPhongMaterial||E.isMeshStandardMaterial||E.isShadowMaterial||E.isShaderMaterial&&E.lights===!0}this.getActiveCubeFace=function(){return B},this.getActiveMipmapLevel=function(){return H},this.getRenderTarget=function(){return J},this.setRenderTargetTextures=function(E,k,K){const q=ze.get(E);q.__autoAllocateDepthBuffer=E.resolveDepthBuffer===!1,q.__autoAllocateDepthBuffer===!1&&(q.__useRenderToTexture=!1),ze.get(E.texture).__webglTexture=k,ze.get(E.depthTexture).__webglTexture=q.__autoAllocateDepthBuffer?void 0:K,q.__hasExternalTextures=!0},this.setRenderTargetFramebuffer=function(E,k){const K=ze.get(E);K.__webglFramebuffer=k,K.__useDefaultFramebuffer=k===void 0},this.setRenderTarget=function(E,k=0,K=0){J=E,B=k,H=K;let q=null,X=!1,Ae=!1;if(E){const Ee=ze.get(E);if(Ee.__useDefaultFramebuffer!==void 0){ye.bindFramebuffer(O.FRAMEBUFFER,Ee.__webglFramebuffer),Y.copy(E.viewport),pe.copy(E.scissor),he=E.scissorTest,ye.viewport(Y),ye.scissor(pe),ye.setScissorTest(he),G=-1;return}else if(Ee.__webglFramebuffer===void 0)Xe.setupRenderTarget(E);else if(Ee.__hasExternalTextures)Xe.rebindTextures(E,ze.get(E.texture).__webglTexture,ze.get(E.depthTexture).__webglTexture);else if(E.depthBuffer){const Qe=E.depthTexture;if(Ee.__boundDepthTexture!==Qe){if(Qe!==null&&ze.has(Qe)&&(E.width!==Qe.image.width||E.height!==Qe.image.height))throw new Error("THREE.WebGLRenderer: Attached DepthTexture is initialized to the incorrect size.");Xe.setupDepthRenderbuffer(E)}}const Le=E.texture;(Le.isData3DTexture||Le.isDataArrayTexture||Le.isCompressedArrayTexture)&&(Ae=!0);const ke=ze.get(E).__webglFramebuffer;E.isWebGLCubeRenderTarget?(Array.isArray(ke[k])?q=ke[k][K]:q=ke[k],X=!0):E.samples>0&&Xe.useMultisampledRTT(E)===!1?q=ze.get(E).__webglMultisampledFramebuffer:Array.isArray(ke)?q=ke[K]:q=ke,Y.copy(E.viewport),pe.copy(E.scissor),he=E.scissorTest}else Y.copy(se).multiplyScalar(de).floor(),pe.copy(le).multiplyScalar(de).floor(),he=De;if(K!==0&&(q=I),ye.bindFramebuffer(O.FRAMEBUFFER,q)&&ye.drawBuffers(E,q),ye.viewport(Y),ye.scissor(pe),ye.setScissorTest(he),X){const Ee=ze.get(E.texture);O.framebufferTexture2D(O.FRAMEBUFFER,O.COLOR_ATTACHMENT0,O.TEXTURE_CUBE_MAP_POSITIVE_X+k,Ee.__webglTexture,K)}else if(Ae){const Ee=k;for(let Le=0;Le<E.textures.length;Le++){const ke=ze.get(E.textures[Le]);O.framebufferTextureLayer(O.FRAMEBUFFER,O.COLOR_ATTACHMENT0+Le,ke.__webglTexture,K,Ee)}}else if(E!==null&&K!==0){const Ee=ze.get(E.texture);O.framebufferTexture2D(O.FRAMEBUFFER,O.COLOR_ATTACHMENT0,O.TEXTURE_2D,Ee.__webglTexture,K)}G=-1};function Dd(E){const k=ze.get(E);return(k.__readFormat!==E.format||k.__readType!==E.type)&&(k.__readFormat=E.format,k.__readType=E.type,k.__formatReadable=gt.textureFormatReadable(E.format),k.__typeReadable=gt.textureTypeReadable(E.type)),k}this.readRenderTargetPixels=function(E,k,K,q,X,Ae,Fe,Ee=0){if(!(E&&E.isWebGLRenderTarget)){Ke("WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");return}let Le=ze.get(E).__webglFramebuffer;if(E.isWebGLCubeRenderTarget&&Fe!==void 0&&(Le=Le[Fe],Array.isArray(Le)&&(Le=Le[0])),Le){ye.bindFramebuffer(O.FRAMEBUFFER,Le);try{const ke=E.textures[Ee],Qe=ke.format,dt=ke.type;E.textures.length>1&&O.readBuffer(O.COLOR_ATTACHMENT0+Ee);const Ue=Dd(ke);if(Ue.__formatReadable===!1){Ke("WebGLRenderer.readRenderTargetPixels: renderTarget is not in RGBA or implementation defined format.");return}if(Ue.__typeReadable===!1){Ke("WebGLRenderer.readRenderTargetPixels: renderTarget is not in UnsignedByteType or implementation defined type.");return}k>=0&&k<=E.width-q&&K>=0&&K<=E.height-X&&O.readPixels(k,K,q,X,xe.convert(Qe),xe.convert(dt),Ae)}finally{const ke=J!==null?ze.get(J).__webglFramebuffer:null;ye.bindFramebuffer(O.FRAMEBUFFER,ke)}}},this.readRenderTargetPixelsAsync=async function(E,k,K,q,X,Ae,Fe,Ee=0){if(!(E&&E.isWebGLRenderTarget))throw new Error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");let Le=ze.get(E).__webglFramebuffer;if(E.isWebGLCubeRenderTarget&&Fe!==void 0&&(Le=Le[Fe],Array.isArray(Le)&&(Le=Le[0])),Le)if(k>=0&&k<=E.width-q&&K>=0&&K<=E.height-X){ye.bindFramebuffer(O.FRAMEBUFFER,Le);const ke=E.textures[Ee],Qe=ke.format,dt=ke.type;E.textures.length>1&&O.readBuffer(O.COLOR_ATTACHMENT0+Ee);const Ue=Dd(ke);if(Ue.__formatReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in RGBA or implementation defined format.");if(Ue.__typeReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in UnsignedByteType or implementation defined type.");const ft=O.createBuffer();O.bindBuffer(O.PIXEL_PACK_BUFFER,ft),O.bufferData(O.PIXEL_PACK_BUFFER,Ae.byteLength,O.STREAM_READ),O.readPixels(k,K,q,X,xe.convert(Qe),xe.convert(dt),0),O.bindBuffer(O.PIXEL_PACK_BUFFER,null);const Ht=J!==null?ze.get(J).__webglFramebuffer:null;ye.bindFramebuffer(O.FRAMEBUFFER,Ht);const Pt=O.fenceSync(O.SYNC_GPU_COMMANDS_COMPLETE,0);return O.flush(),await zb(O,Pt,4),O.bindBuffer(O.PIXEL_PACK_BUFFER,ft),O.getBufferSubData(O.PIXEL_PACK_BUFFER,0,Ae),O.bindBuffer(O.PIXEL_PACK_BUFFER,null),O.deleteBuffer(ft),O.deleteSync(Pt),Ae}else throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: requested read bounds are out of range.")},this.copyFramebufferToTexture=function(E,k=null,K=0){const q=Math.pow(2,-K),X=Math.floor(E.image.width*q),Ae=Math.floor(E.image.height*q),Fe=k!==null?k.x:0,Ee=k!==null?k.y:0;Xe.setTexture2D(E,0),O.copyTexSubImage2D(O.TEXTURE_2D,K,0,0,Fe,Ee,X,Ae),ye.unbindTexture()},this.copyTextureToTexture=function(E,k,K=null,q=null,X=0,Ae=0){let Fe,Ee,Le,ke,Qe,dt,Ue,ft,Ht;const Pt=E.isCompressedTexture?E.mipmaps[Ae]:E.image;if(K!==null)Fe=K.max.x-K.min.x,Ee=K.max.y-K.min.y,Le=K.isBox3?K.max.z-K.min.z:1,ke=K.min.x,Qe=K.min.y,dt=K.isBox3?K.min.z:0;else{const vt=Math.pow(2,-X);Fe=Math.floor(Pt.width*vt),Ee=Math.floor(Pt.height*vt),E.isDataArrayTexture?Le=Pt.depth:E.isData3DTexture?Le=Math.floor(Pt.depth*vt):Le=1,ke=0,Qe=0,dt=0}q!==null?(Ue=q.x,ft=q.y,Ht=q.z):(Ue=0,ft=0,Ht=0);const Rt=xe.convert(k.format),ln=xe.convert(k.type);let Oe;k.isData3DTexture?(Xe.setTexture3D(k,0),Oe=O.TEXTURE_3D):k.isDataArrayTexture||k.isCompressedArrayTexture?(Xe.setTexture2DArray(k,0),Oe=O.TEXTURE_2D_ARRAY):(Xe.setTexture2D(k,0),Oe=O.TEXTURE_2D),ye.activeTexture(O.TEXTURE0),ye.pixelStorei(O.UNPACK_FLIP_Y_WEBGL,k.flipY),ye.pixelStorei(O.UNPACK_PREMULTIPLY_ALPHA_WEBGL,k.premultiplyAlpha),ye.pixelStorei(O.UNPACK_ALIGNMENT,k.unpackAlignment);const gn=ye.getParameter(O.UNPACK_ROW_LENGTH),yt=ye.getParameter(O.UNPACK_IMAGE_HEIGHT),gs=ye.getParameter(O.UNPACK_SKIP_PIXELS),cn=ye.getParameter(O.UNPACK_SKIP_ROWS),oo=ye.getParameter(O.UNPACK_SKIP_IMAGES);ye.pixelStorei(O.UNPACK_ROW_LENGTH,Pt.width),ye.pixelStorei(O.UNPACK_IMAGE_HEIGHT,Pt.height),ye.pixelStorei(O.UNPACK_SKIP_PIXELS,ke),ye.pixelStorei(O.UNPACK_SKIP_ROWS,Qe),ye.pixelStorei(O.UNPACK_SKIP_IMAGES,dt);const Ji=E.isDataArrayTexture||E.isData3DTexture,bs=k.isDataArrayTexture||k.isData3DTexture;if(E.isDepthTexture){const vt=ze.get(E),an=ze.get(k),ei=ze.get(vt.__renderTarget),It=ze.get(an.__renderTarget);ye.bindFramebuffer(O.READ_FRAMEBUFFER,ei.__webglFramebuffer),ye.bindFramebuffer(O.DRAW_FRAMEBUFFER,It.__webglFramebuffer);for(let Qt=0;Qt<Le;Qt++)Ji&&(O.framebufferTextureLayer(O.READ_FRAMEBUFFER,O.COLOR_ATTACHMENT0,ze.get(E).__webglTexture,X,dt+Qt),O.framebufferTextureLayer(O.DRAW_FRAMEBUFFER,O.COLOR_ATTACHMENT0,ze.get(k).__webglTexture,Ae,Ht+Qt)),O.blitFramebuffer(ke,Qe,ke+Fe,Qe+Ee,Ue,ft,Ue+Fe,ft+Ee,O.DEPTH_BUFFER_BIT,O.NEAREST);ye.bindFramebuffer(O.READ_FRAMEBUFFER,null),ye.bindFramebuffer(O.DRAW_FRAMEBUFFER,null)}else if(X!==0||E.isRenderTargetTexture||ze.has(E)){const vt=ze.get(E),an=ze.get(k);ye.bindFramebuffer(O.READ_FRAMEBUFFER,C),ye.bindFramebuffer(O.DRAW_FRAMEBUFFER,U);for(let ei=0;ei<Le;ei++)Ji?O.framebufferTextureLayer(O.READ_FRAMEBUFFER,O.COLOR_ATTACHMENT0,vt.__webglTexture,X,dt+ei):O.framebufferTexture2D(O.READ_FRAMEBUFFER,O.COLOR_ATTACHMENT0,O.TEXTURE_2D,vt.__webglTexture,X),bs?O.framebufferTextureLayer(O.DRAW_FRAMEBUFFER,O.COLOR_ATTACHMENT0,an.__webglTexture,Ae,Ht+ei):O.framebufferTexture2D(O.DRAW_FRAMEBUFFER,O.COLOR_ATTACHMENT0,O.TEXTURE_2D,an.__webglTexture,Ae),X!==0?O.blitFramebuffer(ke,Qe,ke+Fe,Qe+Ee,Ue,ft,Ue+Fe,ft+Ee,O.COLOR_BUFFER_BIT,O.NEAREST):bs?O.copyTexSubImage3D(Oe,Ae,Ue,ft,Ht+ei,ke,Qe,Fe,Ee):O.copyTexSubImage2D(Oe,Ae,Ue,ft,ke,Qe,Fe,Ee);ye.bindFramebuffer(O.READ_FRAMEBUFFER,null),ye.bindFramebuffer(O.DRAW_FRAMEBUFFER,null)}else bs?E.isDataTexture||E.isData3DTexture?O.texSubImage3D(Oe,Ae,Ue,ft,Ht,Fe,Ee,Le,Rt,ln,Pt.data):k.isCompressedArrayTexture?O.compressedTexSubImage3D(Oe,Ae,Ue,ft,Ht,Fe,Ee,Le,Rt,Pt.data):O.texSubImage3D(Oe,Ae,Ue,ft,Ht,Fe,Ee,Le,Rt,ln,Pt):E.isDataTexture?O.texSubImage2D(O.TEXTURE_2D,Ae,Ue,ft,Fe,Ee,Rt,ln,Pt.data):E.isCompressedTexture?O.compressedTexSubImage2D(O.TEXTURE_2D,Ae,Ue,ft,Pt.width,Pt.height,Rt,Pt.data):O.texSubImage2D(O.TEXTURE_2D,Ae,Ue,ft,Fe,Ee,Rt,ln,Pt);ye.pixelStorei(O.UNPACK_ROW_LENGTH,gn),ye.pixelStorei(O.UNPACK_IMAGE_HEIGHT,yt),ye.pixelStorei(O.UNPACK_SKIP_PIXELS,gs),ye.pixelStorei(O.UNPACK_SKIP_ROWS,cn),ye.pixelStorei(O.UNPACK_SKIP_IMAGES,oo),Ae===0&&k.generateMipmaps===!0&&k.mipmapsAutoUpdate===!0&&O.generateMipmap(Oe),ye.unbindTexture()},this.initRenderTarget=function(E){ze.get(E).__webglFramebuffer===void 0&&Xe.setupRenderTarget(E)},this.initTexture=function(E){E.isCubeTexture?Xe.setTextureCube(E,0):E.isData3DTexture?Xe.setTexture3D(E,0):E.isDataArrayTexture||E.isCompressedArrayTexture?Xe.setTexture2DArray(E,0):Xe.setTexture2D(E,0),ye.unbindTexture()},this.resetState=function(){B=0,H=0,J=null,ye.reset(),we.reset()},typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}get coordinateSystem(){return ai}get outputColorSpace(){return this._outputColorSpace}set outputColorSpace(e){this._outputColorSpace=e;const t=this.getContext();t.drawingBufferColorSpace=ut._getDrawingBufferColorSpace(e),t.unpackColorSpace=ut._getUnpackColorSpace()}}class ld{constructor(){this.isPass=!0,this.enabled=!0,this.needsSwap=!0,this.clear=!1,this.renderToScreen=!1}setSize(){}render(){console.error("THREE.Pass: .render() must be implemented in derived pass.")}dispose(){}}const $M=new Xl(-1,1,1,-1,0,1);class YM extends Gt{constructor(){super(),this.setAttribute("position",new xt([-1,3,0,-1,-1,0,3,-1,0],3)),this.setAttribute("uv",new xt([0,2,0,0,2,0],2))}}const JM=new YM;class cd{constructor(e){this._mesh=new ht(JM,e)}dispose(){this._mesh.geometry.dispose()}render(e){e.render(this._mesh,$M)}get material(){return this._mesh.material}set material(e){this._mesh.material=e}}class ZM extends ld{constructor(e,t="tDiffuse"){super(),this.textureID=t,this.uniforms=null,this.material=null,e instanceof kt?(this.uniforms=e.uniforms,this.material=e):e&&(this.uniforms=Vi.clone(e.uniforms),this.material=new kt({name:e.name!==void 0?e.name:"unspecified",defines:Object.assign({},e.defines),uniforms:this.uniforms,vertexShader:e.vertexShader,fragmentShader:e.fragmentShader})),this._fsQuad=new cd(this.material)}render(e,t,n){this.uniforms[this.textureID]&&(this.uniforms[this.textureID].value=n.texture),this._fsQuad.material=this.material,this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(t),this.clear&&e.clear(e.autoClearColor,e.autoClearDepth,e.autoClearStencil),this._fsQuad.render(e))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const G0=`
  float sun(vec3 p) {
    float z = p.z + .36;
    vec2 q = p.xy + vec2(-1.28, .79) * z;
    vec2 edge = abs(q - vec2(-1.21,.89));
    float frame = smoothstep(.0, .065, edge.x) * smoothstep(.0, .07, abs(q.y - .65));
    return frame * (1. - smoothstep(.575, .68, edge.x)) *
      (1. - smoothstep(.66, .745, edge.y)) * smoothstep(0., .08, z) *
      (1. - smoothstep(.25, .85, z));
  }`;class QM extends ZM{needsDepthTexture=!0;lamp=new D;focus(e,t,n,s){this.uniforms.sunScale.value=s,this.uniforms.steps.value=t?12:8,n?n.getWorldPosition(this.lamp):this.lamp.set(-.42,.2,-.1),this.uniforms.focalDistance.value=t?-this.lamp.applyMatrix4(e.matrixWorldInverse).z:0}setDepthTexture(e){this.uniforms.depthMap.value=e}constructor(e){super({uniforms:{steps:{value:12},sunScale:{value:1},focalDistance:{value:0},tDiffuse:{value:null},depthMap:{value:null},unproject:{value:null},world:{value:null}},vertexShader:`
        varying vec2 at;
        void main(){ at = uv; gl_Position = vec4(position.xy,0.,1.); }`,fragmentShader:`
        varying vec2 at;
        uniform sampler2D tDiffuse, depthMap;
        uniform mat4 unproject, world;
        uniform float focalDistance, sunScale;
        uniform int steps;
        ${G0}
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
        }`}),this.uniforms.unproject.value=e.projectionMatrixInverse,this.uniforms.world.value=e.matrixWorld}}function ew(){const i=new Gt,e=new Float32Array(750);for(let s=0;s<e.length;s++)e[s]=Wa.seededRandom(s+53);i.setAttribute("position",new Rn(e,3));const t=new kt({transparent:!0,depthWrite:!1,blending:Ia,uniforms:{seconds:{value:0}},vertexShader:`
      uniform float seconds;
      varying float opacity;
      ${G0}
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
      }`}),n=new c0(i,t);return n.frustumCulled=!1,n}function tw(){const i=new kt({transparent:!0,depthWrite:!1,side:Un,uniforms:{seconds:{value:0}},vertexShader:`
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
      }`}),e=new ht(new Jn(.135,.16),i);return e.position.set(-.205,.165,.127),e}var nw=(function(){var i="b9H79Tebbbe8Fv9Gbb9Gvuuuuueu9Giuuub9Geueu9Giuuueuixkbeeeddddillviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbeY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVbdE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbiL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtblK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WboY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbrl79IV9Rbwq:VZkdbk:XYi5ud9:du8Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaicefhxcj;abad9Uc;WFbGcjdadca0EhmaialfgPar9Rgoadfhsavaoadz:jjjjbgzceVhHcbhOdndninaeaO9nmeaPax9RaD6mdamaeaO9RaOamfgoae6EgAcsfglc9WGhCabaOad2fhXaAcethQaxaDfhiaOaeaoaeao6E9RhLalcl4cifcd4hKazcj;cbfaAfhYcbh8AazcjdfhEaHh3incbh5dnawTmbaxa8Acd4fRbbh5kcbh8Eazcj;cbfhqinaih8Fdndndndna5a8Ecet4ciGgoc9:fPdebdkaPa8F9RaA6mrazcj;cbfa8EaA2fa8FaAz:jjjjb8Aa8FaAfhixdkazcj;cbfa8EaA2fcbaAz:kjjjb8Aa8FhixekaPa8F9RaK6mva8FaKfhidnaCTmbaPai9RcK6mbaocdtc:q:G:cjbfcj:G:cjbawEhaczhrcbhlinargoc9Wfghaqfhrdndndndndndnaaa8Fahco4fRbbalcoG4ciGcdtfydbPDbedvivvvlvkar9cb83bwar9cb83bbxlkarcbaiRbdai8Xbb9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbaqaofgrcGfcbaicdfa8J9c8N1:NfghRbbag9cjjjjjw:dg8J9qE86bbarcVfcbaha8J9c8M1:NfghRbbag9cjjjjjl:dg8J9qE86bbarc7fcbaha8J9c8L1:NfghRbbag9cjjjjjd:dg8J9qE86bbarctfcbaha8J9c8K1:NfghRbbag9cjjjjje:dg8J9qE86bbarc91fcbaha8J9c8J1:NfghRbbag9cjjjj;ab:dg8J9qE86bbarc4fcbaha8J9cg1:NfghRbbag9cjjjja:dg8J9qE86bbarc93fcbaha8J9ch1:NfghRbbag9cjjjjz:dgg9qE86bbarc94fcbahag9ca1:NfghRbbai8Xbe9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbarc95fcbaha8J9c8N1:NfgiRbbag9cjjjjjw:dg8J9qE86bbarc96fcbaia8J9c8M1:NfgiRbbag9cjjjjjl:dg8J9qE86bbarc97fcbaia8J9c8L1:NfgiRbbag9cjjjjjd:dg8J9qE86bbarc98fcbaia8J9c8K1:NfgiRbbag9cjjjjje:dg8J9qE86bbarc99fcbaia8J9c8J1:NfgiRbbag9cjjjj;ab:dg8J9qE86bbarc9:fcbaia8J9cg1:NfgiRbbag9cjjjja:dg8J9qE86bbarcufcbaia8J9ch1:NfgiRbbag9cjjjjz:dgg9qE86bbaiag9ca1:NfhixikaraiRblaiRbbghco4g8Ka8KciSg8KE86bbaqaofgrcGfaiclfa8Kfg8KRbbahcl4ciGg8La8LciSg8LE86bbarcVfa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc7fa8Ka8Lfg8KRbbahciGghahciSghE86bbarctfa8Kahfg8KRbbaiRbeghco4g8La8LciSg8LE86bbarc91fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc4fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc93fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc94fa8Kahfg8KRbbaiRbdghco4g8La8LciSg8LE86bbarc95fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc96fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc97fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc98fa8KahfghRbbaiRbigico4g8Ka8KciSg8KE86bbarc99faha8KfghRbbaicl4ciGg8Ka8KciSg8KE86bbarc9:faha8KfghRbbaicd4ciGg8Ka8KciSg8KE86bbarcufaha8KfgrRbbaiciGgiaiciSgiE86bbaraifhixdkaraiRbwaiRbbghcl4g8Ka8KcsSg8KE86bbaqaofgrcGfaicwfa8Kfg8KRbbahcsGghahcsSghE86bbarcVfa8KahfghRbbaiRbeg8Kcl4g8La8LcsSg8LE86bbarc7faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarctfaha8KfghRbbaiRbdg8Kcl4g8La8LcsSg8LE86bbarc91faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc4faha8KfghRbbaiRbig8Kcl4g8La8LcsSg8LE86bbarc93faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc94faha8KfghRbbaiRblg8Kcl4g8La8LcsSg8LE86bbarc95faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc96faha8KfghRbbaiRbvg8Kcl4g8La8LcsSg8LE86bbarc97faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc98faha8KfghRbbaiRbog8Kcl4g8La8LcsSg8LE86bbarc99faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc9:faha8KfghRbbaiRbrgicl4g8Ka8KcsSg8KE86bbarcufaha8KfgrRbbaicsGgiaicsSgiE86bbaraifhixekarai8Pbw83bwarai8Pbb83bbaiczfhikdnaoaC9pmbalcdfhlaoczfhraPai9RcL0mekkaoaC6moaimexokaCmva8FTmvkaqaAfhqa8Ecefg8Ecl9hmbkdndndndnawTmbasa8Acd4fRbbgociGPlbedrbkaATmdaza8Afh8Fazcj;cbfhhcbh8EaEhaina8FRbbhraahocbhlinaoahalfRbbgqce4cbaqceG9R7arfgr86bbaoadfhoaAalcefgl9hmbkaacefhaa8Fcefh8FahaAfhha8Ecefg8Ecl9hmbxikkaATmeaza8Afhaazcj;cbfhhcbhoceh8EaYh8FinaEaofhlaa8Vbbhrcbhoinala8FaofRbbcwtahaofRbbgqVc;:FiGce4cbaqceG9R7arfgr87bbaladfhlaLaocefgofmbka8FaQfh8FcdhoaacdfhaahaQfhha8EceGhlcbh8EalmbxdkkaATmbaocl4h8Eaza8AfRbbhqcwhoa3hlinalRbbaotaqVhqalcefhlaocwfgoca9hmbkcbhhaEh8FaYhainazcj;cbfahfRbbhrcwhoaahlinalRbbaotarVhralaAfhlaocwfgoca9hmbkara8E94aq7hqcbhoa8Fhlinalaqao486bbalcefhlaocwfgoca9hmbka8Fadfh8FaacefhaahcefghaA9hmbkkaEclfhEa3clfh3a8Aclfg8Aad6mbkaXazcjdfaAad2z:jjjjb8AazazcjdfaAcufad2fadz:jjjjb8AaAaOfhOaihxaimbkc9:hoxdkcbc99aPax9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaok:ysezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecjez:kjjjb8Aav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk:Lvoeue99dud99eud99dndnadcl9hmbaeTmeindndnabcdfgd8Sbb:Yab8Sbbgi:Ygl:l:tabcefgv8Sbbgo:Ygr:l:tgwJbb;:9cawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai86bbdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad86bbdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad86bbabclfhbaecufgembxdkkaeTmbindndnabclfgd8Ueb:Yab8Uebgi:Ygl:l:tabcdfgv8Uebgo:Ygr:l:tgwJb;:FSawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai87ebdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad87ebdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad87ebabcwfhbaecufgembkkk:4ioiue99dud99dud99dnaeTmbcbhiabhlindndnal8Uebgv:YgoJ:ji:1Salcof8UebgrciVgw:Y:vgDNJbbbZJbbb:;avcu9kEMgq:lJbbb9p9DTmbaq:Ohkxekcjjjj94hkkalclf8Uebhvalcdf8UebhxalarcefciGcetfak87ebdndnax:YgqaDNJbbbZJbbb:;axcu9kEMgm:lJbbb9p9DTmbam:Ohxxekcjjjj94hxkabaiarciGgkfcd7cetfax87ebdndnav:YgmaDNJbbbZJbbb:;avcu9kEMgP:lJbbb9p9DTmbaP:Ohvxekcjjjj94hvkalarcufciGcetfav87ebdndnawaw2:ZgPaPMaoaoN:taqaqN:tamamN:tgoJbbbbaoJbbbb9GE:raDNJbbbZMgD:lJbbb9p9DTmbaD:Ohrxekcjjjj94hrkalakcetfar87ebalcwfhlaiclfhiaecufgembkkk9mbdnadcd4ae2gdTmbinababydbgecwtcw91:Yaece91cjjj98Gcjjj;8if::NUdbabclfhbadcufgdmbkkk:Tvirud99eudndnadcl9hmbaeTmeindndnabRbbgiabcefgl8Sbbgvabcdfgo8Sbbgrf9R:YJbbuJabcifgwRbbgdce4adVgDcd4aDVgDcl4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax86bbdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao86bbdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai86bbdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad86bbabclfhbaecufgembxdkkaeTmbindndnab8Vebgiabcdfgl8Uebgvabclfgo8Uebgrf9R:YJbFu9habcofgw8Vebgdce4adVgDcd4aDVgDcl4aDVgDcw4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax87ebdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao87ebdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai87ebdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad87ebabcwfhbaecufgembkkk9teiucbcbyd:K:G:cjbgeabcifc98GfgbBd:K:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaik;LeeeudndnaeabVciGTmbabhixekdndnadcz9pmbabhixekabhiinaiaeydbBdbaiclfaeclfydbBdbaicwfaecwfydbBdbaicxfaecxfydbBdbaeczfheaiczfhiadc9Wfgdcs0mbkkadcl6mbinaiaeydbBdbaeclfheaiclfhiadc98fgdci0mbkkdnadTmbinaiaeRbb86bbaicefhiaecefheadcufgdmbkkabk;aeedudndnabciGTmbabhixekaecFeGc:b:c:ew2hldndnadcz9pmbabhixekabhiinaialBdbaicxfalBdbaicwfalBdbaiclfalBdbaiczfhiadc9Wfgdcs0mbkkadcl6mbinaialBdbaiclfhiadc98fgdci0mbkkdnadTmbinaiae86bbaicefhiadcufgdmbkkabkk83dbcj:Gdk8Kbbbbdbbblbbbwbbbbbbbebbbdbbblbbbwbbbbc:K:Gdkl8W:qbb",e="b9H79TebbbeKl9Gbb9Gvuuuuueu9Giuuub9Geueuixkbbebeeddddilve9Weeeviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbdY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVblE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtboK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbrL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WbwY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbDl79IV9Rbqq:W9Dklbzik94evu8Jjjjjbcz9Rhbcbheincbhdcbhiinabcwfadfaicjuaead4ceGglE86bbaialfhiadcefgdcw9hmbkaeai86b:q:W:cjbaecitab8Piw83i:q:G:cjbaecefgecjd9hmbkk:JBl8Aud97dur978Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaialfgxar9RhodnadTgmmbavaoad;8qbbkaicefhPcj;abad9Uc;WFbGcjdadca0EhsdndndnadTmbaoadfhzcbhHinaeaH9nmdaxaP9RaD6miabaHad2fhOaPaDfhAasaeaH9RaHasfae6EgCcsfgocl4cifcd4hXavcj;cbfaoc9WGgQcetfhLavcj;cbfaQci2fhKavcj;cbfaQfhYcbh8Aaoc;ab6hEincbh3dnawTmbaPa8Acd4fRbbh3kcbh5avcj;cbfh8Eindndndndna3a5cet4ciGgoc9:fPdebdkaxaA9RaQ6mwdnaQTmbavcj;cbfa5aQ2faAaQ;8qbbkaAaCfhAxdkaQTmeavcj;cbfa5aQ2fcbaQ;8kbxekaxaA9RaX6moaoclVcbawEhraAaXfhocbhidnaEmbaxao9Rc;Gb6mbcbhlina8EalfhidndndndndndnaAalco4fRbbgqciGarfPDbedibledibkaipxbbbbbbbbbbbbbbbbpklbxlkaiaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiaopbbbpklbaoczfhoxekaiaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcd4ciGarfPDbedibledibkaiczfpxbbbbbbbbbbbbbbbbpklbxlkaiczfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiczfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiczfaopbbbpklbaoczfhoxekaiczfaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcl4ciGarfPDbedibledibkaicafpxbbbbbbbbbbbbbbbbpklbxlkaicafaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaicafaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaicafaopbbbpklbaoczfhoxekaicafaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqco4arfPDbedibledibkaic8Wfpxbbbbbbbbbbbbbbbbpklbxlkaic8Wfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaoclffaqRb:q:W:cjbfhoxikaic8Wfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaocwffaqRb:q:W:cjbfhoxdkaic8Wfaopbbbpklbaoczfhoxekaic8WfaopbbdaoRbbgicitpbi:q:G:cjbaiRb:q:W:cjbgipsaoRbegqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbaiaocdffaqRb:q:W:cjbfhokalc;abfhialcjefaQ0meaihlaxao9Rc;Fb0mbkkdnaiaQ9pmbaici4hlinaxao9RcK6mwa8EaifhqdndndndndndnaAaico4fRbbalcoG4ciGarfPDbedibledibkaqpxbbbbbbbbbbbbbbbbpkbbxlkaqaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaoclffagRb:q:W:cjbfhoxikaqaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaocwffagRb:q:W:cjbfhoxdkaqaopbbbpkbbaoczfhoxekaqaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpkbbahaocdffagRb:q:W:cjbfhokalcdfhlaiczfgiaQ6mbkkaohAaoTmoka8EaQfh8Ea5cefg5cl9hmbkdndndndnawTmbaza8Acd4fRbbglciGPlbedwbkaQTmdavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep9Ta8Fpxeeeeeeeeeeeeeeeegap9op9Hp9rg8Fa8Jp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ugap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp9Ugap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp9Ugap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9AbbbaladfhlaoczfgoaQ6mbxikkaQTmeavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep:nea8Fpxebebebebebebebebgap9op:bep9rg8Fa8Jp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oegap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp:oegap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp:oegap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9AbbbaladfhlaoczfgoaQ6mbxdkkaQTmbcbhocbalcl4gl9Rc8FGhiavcjdfa8Afhrava8Afpbdbhainaravcj;cbfaofpblbg8JaYaofpblbg8KpmbzeHdOiAlCvXoQrLg8LaLaofpblbg8MaKaofpblbg8NpmbzeHdOiAlCvXoQrLgypmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Faap9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8LaypmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwKDYq8AkEx3m5P8Es8Fg8Ja8Ma8NpmwKDYq8AkEx3m5P8Es8Fg8KpmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9AbbbaradfhraoczfgoaQ6mbkka8Aclfg8Aad6mbkdnaCad2goTmbaOavcjdfao;8qbbkdnammbavavcjdfaCcufad2fad;8qbbkaCaHfhHc9:hoaAhPaAmbxlkkaeTmbaDalfhrcbhocuhlinaralaD9RglfaD6mdasaeao9Raoasfae6Eaofgoae6mbkaial9RhPkcbc99axaP9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaokwbz:bjjjbkNsezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecje;8kbav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk;Toio97eue97aec98Ghedndnadcl9hmbaeTmecbhdinababpbbbgicKp:RecKp:Sep;6eglaicwp:RecKp:Sep;6ealp;Geaiczp:RecKp:Sep;6egvp;Gep;Kep;Legopxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgwp9op9rp;Keglpxbb;:9cbb;:9cbb;:9cbb;:9calalp;Meaoaop;Meavaravawp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFbbbFbbbFbbbFbbbp9oaipxbbbFbbbFbbbFbbbFp9op9qalavp;Mearp;Kecwp:RepxbFbbbFbbbFbbbFbbp9op9qaoavp;Mearp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgDaDpbbbgipxbbbbbbFFbbbbbbFFgwp9oabpbbbgoaipmbediwDqkzHOAKY8AEgvczp:Reczp:Sep;6eglaoaipmlvorxmPsCXQL358E8FpxFubbFubbFubbFubbp9op;6eavczp:Sep;6egvp;Gealp;Gep;Kep;Legipxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgqp9op9rp;Keglpxb;:FSb;:FSb;:FSb;:FSalalp;Meaiaip;Meavaravaqp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFFbbFFbbFFbbFFbbp9oaiavp;Mearp;Keczp:Rep9qgialavp;Mearp;KepxFFbbFFbbFFbbFFbbp9oglpmwDKYqk8AExm35Ps8E8Fp9qpkbbabaoawp9oaialpmbezHdiOAlvCXorQLp9qpkbbabcafhbadclfgdae6mbkkk;2ileue97euo97dnaec98GgiTmbcbheinabcKfpx:ji:1S:ji:1S:ji:1S:ji:1SabpbbbglabczfgvpbbbgopmlvorxmPsCXQL358E8Fgrczp:Segwpxibbbibbbibbbibbbp9qp;6egDp;NegqaDaDp;MegDaDp;KealaopmbediwDqkzHOAKY8AEgDczp:Reczp:Sep;6eglalp;MeaDczp:Sep;6egoaop;Mearczp:Reczp:Sep;6egrarp;Mep;Kep;Kep;Lepxbbbbbbbbbbbbbbbbp:4ep;Jep;Mepxbbn0bbn0bbn0bbn0gDp;KepxFFbbFFbbFFbbFFbbgkp9oaqaop;MeaDp;Keczp:Rep9qgoaqalp;MeaDp;Keakp9oaqarp;MeaDp;Keczp:Rep9qgDpmwDKYqk8AExm35Ps8E8Fglp5eawclp:RegqpEi:T:j83ibavalp5baqpEd:T:j83ibabcwfaoaDpmbezHdiOAlvCXorQLgDp5eaqpEe:T:j83ibabaDp5baqpEb:T:j83ibabcafhbaeclfgeai6mbkkkuee97dnadcd4ae2c98GgeTmbcbhdinababpbbbgicwp:Recwp:Sep;6eaicep:SepxbbjFbbjFbbjFbbjFp9opxbbjZbbjZbbjZbbjZp:Uep;Mepkbbabczfhbadclfgdae6mbkkk:Sodw97euaec98Ghedndnadcl9hmbaeTmecbhdinabpxbbuJbbuJbbuJbbuJabpbbbgicKp:TeglaicYp:Tep9qgvcdp:Teavp9qgvclp:Teavp9qgop;6ep;Negvaicwp:RecKp:SegraipxFbbbFbbbFbbbFbbbgwp9ogDp:Uep;6ep;Mepxbbn0bbn0bbn0bbn0gqp;Kecwp:RepxbFbbbFbbbFbbbFbbp9oavaDarp:Xeaiczp:RecKp:Segip:Uep;6ep;Meaqp;Keawp9op9qavaDaraip:Uep:Xep;6ep;Meaqp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qavaoalcep:Rep9oalpxebbbebbbebbbebbbp9op9qp;6ep;Meaqp;KecKp:Rep9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgkpxbFu9hbFu9hbFu9hbFu9habpbbbglakpbbbgrpmlvorxmPsCXQL358E8Fgvczp:TegqavcHp:Tep9qgicdp:Teaip9qgiclp:Teaip9qgicwp:Teaip9qgop;6ep;NegialarpmbediwDqkzHOAKY8AEgDpxFFbbFFbbFFbbFFbbglp9ograDczp:Segwp:Ueavczp:Reczp:SegDp:Xep;6ep;Mepxbbn0bbn0bbn0bbn0gvp;Kealp9oaiarawaDp:Uep:Xep;6ep;Meavp;Keczp:Rep9qgwaiaoaqcep:Rep9oaqpxebbbebbbebbbebbbp9op9qp;6ep;Meavp;Keczp:ReaiaDarp:Uep;6ep;Meavp;Kealp9op9qgipmwDKYqk8AExm35Ps8E8FpkbbabawaipmbezHdiOAlvCXorQLpkbbabcafhbadclfgdae6mbkkk9teiucbcbydj:G:cjbgeabcifc98GfgbBdj:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaikkxebcj:Gdklz:zbb",t=new Uint8Array([0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,3,2,0,0,5,3,1,0,1,12,1,0,10,22,2,12,0,65,0,65,0,65,0,252,10,0,0,11,7,0,65,0,253,15,26,11]),n=new Uint8Array([32,0,65,2,1,106,34,33,3,128,11,4,13,64,6,253,10,7,15,116,127,5,8,12,40,16,19,54,20,9,27,255,113,17,42,67,24,23,146,148,18,14,22,45,70,69,56,114,101,21,25,63,75,136,108,28,118,29,73,115]);if(typeof WebAssembly!="object")return{supported:!1};var s=WebAssembly.validate(t)?o(e):o(i),r,a=WebAssembly.instantiate(s,{}).then(function(p){r=p.instance,r.exports.__wasm_call_ctors()});function o(p){for(var x=new Uint8Array(p.length),y=0;y<p.length;++y){var v=p.charCodeAt(y);x[y]=v>96?v-97:v>64?v-39:v+4}for(var M=0,y=0;y<p.length;++y)x[M++]=x[y]<60?n[x[y]]:(x[y]-60)*64+x[++y];return x.buffer.slice(0,M)}function l(p,x,y,v,M,w,_){var S=p.exports.sbrk,L=v+3&-4,A=S(L*M),R=S(w.length),N=new Uint8Array(p.exports.memory.buffer);N.set(w,R);var I=x(A,v,M,R,w.length);if(I==0&&_&&_(A,L,M),y.set(N.subarray(A,A+v*M)),S(A-S(0)),I!=0)throw new Error("Malformed buffer data: "+I)}var c={NONE:"",OCTAHEDRAL:"meshopt_decodeFilterOct",QUATERNION:"meshopt_decodeFilterQuat",EXPONENTIAL:"meshopt_decodeFilterExp",COLOR:"meshopt_decodeFilterColor"},h={ATTRIBUTES:"meshopt_decodeVertexBuffer",TRIANGLES:"meshopt_decodeIndexBuffer",INDICES:"meshopt_decodeIndexSequence"},u=[],d=0;function f(p){var x={object:new Worker(p),pending:0,requests:{}};return x.object.onmessage=function(y){var v=y.data;x.pending-=v.count,x.requests[v.id][v.action](v.value),delete x.requests[v.id]},x}function m(p){for(var x="self.ready = WebAssembly.instantiate(new Uint8Array(["+new Uint8Array(s)+"]), {}).then(function(result) { result.instance.exports.__wasm_call_ctors(); return result.instance; });self.onmessage = "+g.name+";"+l.toString()+g.toString(),y=new Blob([x],{type:"text/javascript"}),v=URL.createObjectURL(y),M=u.length;M<p;++M)u[M]=f(v);for(var M=p;M<u.length;++M)u[M].object.postMessage({});u.length=p,URL.revokeObjectURL(v)}function b(p,x,y,v,M){for(var w=u[0],_=1;_<u.length;++_)u[_].pending<w.pending&&(w=u[_]);return new Promise(function(S,L){var A=new Uint8Array(y),R=++d;w.pending+=p,w.requests[R]={resolve:S,reject:L},w.object.postMessage({id:R,count:p,size:x,source:A,mode:v,filter:M},[A.buffer])})}function g(p){var x=p.data;self.ready.then(function(y){if(!x.id)return self.close();try{var v=new Uint8Array(x.count*x.size);l(y,y.exports[x.mode],v,x.count,x.size,x.source,y.exports[x.filter]),self.postMessage({id:x.id,count:x.count,action:"resolve",value:v},[v.buffer])}catch(M){self.postMessage({id:x.id,count:x.count,action:"reject",value:M})}})}return{ready:a,supported:!0,useWorkers:function(p){m(p)},decodeVertexBuffer:function(p,x,y,v,M){l(r,r.exports.meshopt_decodeVertexBuffer,p,x,y,v,r.exports[c[M]])},decodeIndexBuffer:function(p,x,y,v){l(r,r.exports.meshopt_decodeIndexBuffer,p,x,y,v)},decodeIndexSequence:function(p,x,y,v){l(r,r.exports.meshopt_decodeIndexSequence,p,x,y,v)},decodeGltfBuffer:function(p,x,y,v,M,w){l(r,r.exports[h[M]],p,x,y,v,r.exports[c[w]])},decodeGltfBufferAsync:function(p,x,y,v,M){return u.length>0?b(p,x,y,h[v],c[M]):a.then(function(){var w=new Uint8Array(p*x);return l(r,r.exports[h[v]],w,p,x,y,r.exports[c[M]]),w})}}})();function xp(i,e){if(e===Rb)return console.warn("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Geometry already defined as triangles."),i;if(e===tu||e===Xm){let t=i.getIndex();if(t===null){const r=[],a=i.getAttribute("position");if(a!==void 0){for(let o=0;o<a.count;o++)r.push(o);i.setIndex(r),t=i.getIndex()}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Undefined position attribute. Processing not possible."),i}const n=t.count-2,s=[];if(e===tu)for(let r=1;r<=n;r++)s.push(t.getX(0)),s.push(t.getX(r)),s.push(t.getX(r+1));else for(let r=0;r<n;r++)r%2===0?(s.push(t.getX(r)),s.push(t.getX(r+1)),s.push(t.getX(r+2))):(s.push(t.getX(r+2)),s.push(t.getX(r+1)),s.push(t.getX(r)));return s.length/3!==n&&console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unable to generate correct amount of triangles."),i.setIndex(s),i.clearGroups(),i}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unknown draw mode:",e),i}function iw(i){const e=new Map,t=new Map,n=i.clone();return H0(i,n,function(s,r){e.set(r,s),t.set(s,r)}),n.traverse(function(s){if(!s.isSkinnedMesh)return;const r=s,a=e.get(s),o=a.skeleton.bones;r.skeleton=a.skeleton.clone(),r.bindMatrix.copy(a.bindMatrix),r.skeleton.bones=o.map(function(l){return t.get(l)}),r.bind(r.skeleton,r.bindMatrix)}),n}function H0(i,e,t){t(i,e);for(let n=0;n<i.children.length;n++)H0(i.children[n],e.children[n],t)}class V0 extends Hs{constructor(e){super(e),this.dracoLoader=null,this.ktx2Loader=null,this.meshoptDecoder=null,this.pluginCallbacks=[],this.register(function(t){return new lw(t)}),this.register(function(t){return new cw(t)}),this.register(function(t){return new hw(t)}),this.register(function(t){return new _w(t)}),this.register(function(t){return new xw(t)}),this.register(function(t){return new yw(t)}),this.register(function(t){return new dw(t)}),this.register(function(t){return new fw(t)}),this.register(function(t){return new pw(t)}),this.register(function(t){return new mw(t)}),this.register(function(t){return new ow(t)}),this.register(function(t){return new gw(t)}),this.register(function(t){return new uw(t)}),this.register(function(t){return new vw(t)}),this.register(function(t){return new bw(t)}),this.register(function(t){return new rw(t)}),this.register(function(t){return new yp(t,ct.EXT_MESHOPT_COMPRESSION)}),this.register(function(t){return new yp(t,ct.KHR_MESHOPT_COMPRESSION)}),this.register(function(t){return new Sw(t)})}load(e,t,n,s){const r=this;let a;if(this.resourcePath!=="")a=this.resourcePath;else if(this.path!==""){const c=Pa.extractUrlBase(e);a=Pa.resolveURL(c,this.path)}else a=Pa.extractUrlBase(e);this.manager.itemStart(e);const o=function(c){s?s(c):console.error(c),r.manager.itemError(e),r.manager.itemEnd(e)},l=new td(this.manager);l.setPriority(this.priority),l.setCache(this.cache),l.setPath(this.path),l.setResponseType("arraybuffer"),l.setRequestHeader(this.requestHeader),l.setWithCredentials(this.withCredentials),l.load(e,function(c){try{r.parse(c,a,function(h){t(h),r.manager.itemEnd(e)},o)}catch(h){o(h)}},n,o)}setDRACOLoader(e){return this.dracoLoader=e,this}setKTX2Loader(e){return this.ktx2Loader=e,this}setMeshoptDecoder(e){return this.meshoptDecoder=e,this}register(e){return this.pluginCallbacks.indexOf(e)===-1&&this.pluginCallbacks.push(e),this}unregister(e){return this.pluginCallbacks.indexOf(e)!==-1&&this.pluginCallbacks.splice(this.pluginCallbacks.indexOf(e),1),this}parse(e,t,n,s){let r;const a={},o={},l=new TextDecoder;if(typeof e=="string")r=JSON.parse(e);else if(e instanceof ArrayBuffer)if(l.decode(new Uint8Array(e,0,4))===W0){try{a[ct.KHR_BINARY_GLTF]=new Mw(e)}catch(u){s&&s(u);return}r=JSON.parse(a[ct.KHR_BINARY_GLTF].content)}else r=JSON.parse(l.decode(e));else r=e;if(r.asset===void 0||r.asset.version[0]<2){s&&s(new Error("THREE.GLTFLoader: Unsupported asset. glTF versions >=2.0 are supported."));return}const c=new Uw(r,{path:t||this.resourcePath||"",crossOrigin:this.crossOrigin,priority:this.priority,cache:this.cache,withCredentials:this.withCredentials,requestHeader:this.requestHeader,manager:this.manager,ktx2Loader:this.ktx2Loader,meshoptDecoder:this.meshoptDecoder});c.fileLoader.setRequestHeader(this.requestHeader);for(let h=0;h<this.pluginCallbacks.length;h++){const u=this.pluginCallbacks[h](c);u.name||console.error("THREE.GLTFLoader: Invalid plugin found: missing name"),o[u.name]=u,a[u.name]=!0}if(r.extensionsUsed)for(let h=0;h<r.extensionsUsed.length;++h){const u=r.extensionsUsed[h],d=r.extensionsRequired||[];switch(u){case ct.KHR_MATERIALS_UNLIT:a[u]=new aw;break;case ct.KHR_DRACO_MESH_COMPRESSION:a[u]=new ww(r,this.dracoLoader);break;case ct.KHR_TEXTURE_TRANSFORM:a[u]=new Tw;break;case ct.KHR_MESH_QUANTIZATION:a[u]=new Ew;break;default:d.indexOf(u)>=0&&o[u]===void 0&&console.warn('THREE.GLTFLoader: Unknown extension "'+u+'".')}}c.setExtensions(a),c.setPlugins(o),c.parse(n,s)}parseAsync(e,t){const n=this;return new Promise(function(s,r){n.parse(e,t,s,r)})}}function sw(){let i={};return{get:function(e){return i[e]},add:function(e,t){i[e]=t},remove:function(e){delete i[e]},removeAll:function(){i={}}}}function Ut(i,e,t){const n=i.json.materials[e];return n.extensions&&n.extensions[t]?n.extensions[t]:null}const ct={KHR_BINARY_GLTF:"KHR_binary_glTF",KHR_DRACO_MESH_COMPRESSION:"KHR_draco_mesh_compression",KHR_LIGHTS_PUNCTUAL:"KHR_lights_punctual",KHR_MATERIALS_CLEARCOAT:"KHR_materials_clearcoat",KHR_MATERIALS_DIFFUSE_ROUGHNESS:"KHR_materials_diffuse_roughness",KHR_MATERIALS_DISPERSION:"KHR_materials_dispersion",KHR_MATERIALS_IOR:"KHR_materials_ior",KHR_MATERIALS_SHEEN:"KHR_materials_sheen",KHR_MATERIALS_SPECULAR:"KHR_materials_specular",KHR_MATERIALS_TRANSMISSION:"KHR_materials_transmission",KHR_MATERIALS_IRIDESCENCE:"KHR_materials_iridescence",KHR_MATERIALS_ANISOTROPY:"KHR_materials_anisotropy",KHR_MATERIALS_UNLIT:"KHR_materials_unlit",KHR_MATERIALS_VOLUME:"KHR_materials_volume",KHR_TEXTURE_BASISU:"KHR_texture_basisu",KHR_TEXTURE_TRANSFORM:"KHR_texture_transform",KHR_MESH_QUANTIZATION:"KHR_mesh_quantization",KHR_MATERIALS_EMISSIVE_STRENGTH:"KHR_materials_emissive_strength",EXT_MATERIALS_BUMP:"EXT_materials_bump",EXT_TEXTURE_WEBP:"EXT_texture_webp",EXT_TEXTURE_AVIF:"EXT_texture_avif",EXT_MESHOPT_COMPRESSION:"EXT_meshopt_compression",KHR_MESHOPT_COMPRESSION:"KHR_meshopt_compression",EXT_MESH_GPU_INSTANCING:"EXT_mesh_gpu_instancing"};class rw{constructor(e){this.parser=e,this.name=ct.KHR_LIGHTS_PUNCTUAL,this.cache={refs:{},uses:{}}}_markDefs(){const e=this.parser,t=this.parser.json.nodes||[];for(let n=0,s=t.length;n<s;n++){const r=t[n];r.extensions&&r.extensions[this.name]&&r.extensions[this.name].light!==void 0&&e._addNodeRef(this.cache,r.extensions[this.name].light)}}_loadLight(e){const t=this.parser,n="light:"+e;let s=t.cache.get(n);if(s)return s;const r=t.json,l=((r.extensions&&r.extensions[this.name]||{}).lights||[])[e];let c;const h=new Be(16777215);l.color!==void 0&&h.setRGB(l.color[0],l.color[1],l.color[2],Cn);const u=l.range!==void 0?l.range:0;switch(l.type){case"directional":c=new au(h),c.target.position.set(0,0,-1),c.add(c.target);break;case"point":c=new C0(h),c.distance=u;break;case"spot":c=new id(h),c.distance=u,l.spot=l.spot||{},l.spot.innerConeAngle=l.spot.innerConeAngle!==void 0?l.spot.innerConeAngle:0,l.spot.outerConeAngle=l.spot.outerConeAngle!==void 0?l.spot.outerConeAngle:Math.PI/4,c.angle=l.spot.outerConeAngle,c.penumbra=1-l.spot.innerConeAngle/l.spot.outerConeAngle,c.target.position.set(0,0,-1),c.add(c.target);break;default:throw new Error("THREE.GLTFLoader: Unexpected light type: "+l.type)}return c.position.set(0,0,0),pi(c,l),l.intensity!==void 0&&(c.intensity=l.intensity),c.name=t.createUniqueName(l.name||"light_"+e),s=Promise.resolve(c),t.cache.add(n,s),s}getDependency(e,t){if(e==="light")return this._loadLight(t)}createNodeAttachment(e){const t=this,n=this.parser,r=n.json.nodes[e],o=(r.extensions&&r.extensions[this.name]||{}).light;return o===void 0?null:this._loadLight(o).then(function(l){return n._getNodeRef(t.cache,o,l)})}}class aw{constructor(){this.name=ct.KHR_MATERIALS_UNLIT}getMaterialType(){return $n}extendParams(e,t,n){const s=[];e.color=new Be(1,1,1),e.opacity=1;const r=t.pbrMetallicRoughness;if(r){if(Array.isArray(r.baseColorFactor)){const a=r.baseColorFactor;e.color.setRGB(a[0],a[1],a[2],Cn),e.opacity=a[3]}r.baseColorTexture!==void 0&&s.push(n.assignTexture(e,"map",r.baseColorTexture,Ot))}return Promise.all(s)}}class ow{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_EMISSIVE_STRENGTH}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);return n===null||n.emissiveStrength!==void 0&&(t.emissiveIntensity=n.emissiveStrength),Promise.resolve()}}class lw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_CLEARCOAT}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(n.clearcoatFactor!==void 0&&(t.clearcoat=n.clearcoatFactor),n.clearcoatTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatMap",n.clearcoatTexture)),n.clearcoatRoughnessFactor!==void 0&&(t.clearcoatRoughness=n.clearcoatRoughnessFactor),n.clearcoatRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatRoughnessMap",n.clearcoatRoughnessTexture)),n.clearcoatNormalTexture!==void 0&&(s.push(this.parser.assignTexture(t,"clearcoatNormalMap",n.clearcoatNormalTexture)),n.clearcoatNormalTexture.scale!==void 0)){const r=n.clearcoatNormalTexture.scale;t.clearcoatNormalScale=new re(r,r)}return Promise.all(s)}}class cw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_DIFFUSE_ROUGHNESS}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.diffuseRoughness=n.diffuseRoughnessFactor!==void 0?n.diffuseRoughnessFactor:0,n.diffuseRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"diffuseRoughnessMap",n.diffuseRoughnessTexture)),Promise.all(s)}}class hw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_DISPERSION}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);return n===null||(t.dispersion=n.dispersion!==void 0?n.dispersion:0),Promise.resolve()}}class uw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_IRIDESCENCE}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.iridescenceFactor!==void 0&&(t.iridescence=n.iridescenceFactor),n.iridescenceTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceMap",n.iridescenceTexture)),n.iridescenceIor!==void 0&&(t.iridescenceIOR=n.iridescenceIor),n.iridescenceThicknessMinimum!==void 0&&(t.iridescenceThicknessMinimum=n.iridescenceThicknessMinimum),n.iridescenceThicknessMaximum!==void 0&&(t.iridescenceThicknessMaximum=n.iridescenceThicknessMaximum),n.iridescenceThicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceThicknessMap",n.iridescenceThicknessTexture)),Promise.all(s)}}class dw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_SHEEN}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(t.sheenColor=new Be(0,0,0),t.sheenRoughness=0,t.sheen=1,n.sheenColorFactor!==void 0){const r=n.sheenColorFactor;t.sheenColor.setRGB(r[0],r[1],r[2],Cn)}return n.sheenRoughnessFactor!==void 0&&(t.sheenRoughness=n.sheenRoughnessFactor),n.sheenColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenColorMap",n.sheenColorTexture,Ot)),n.sheenRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenRoughnessMap",n.sheenRoughnessTexture)),Promise.all(s)}}class fw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_TRANSMISSION}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.transmissionFactor!==void 0&&(t.transmission=n.transmissionFactor),n.transmissionTexture!==void 0&&s.push(this.parser.assignTexture(t,"transmissionMap",n.transmissionTexture)),Promise.all(s)}}class pw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_VOLUME}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.thickness=n.thicknessFactor!==void 0?n.thicknessFactor:0,n.thicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"thicknessMap",n.thicknessTexture)),t.attenuationDistance=n.attenuationDistance||1/0;const r=n.attenuationColor||[1,1,1];return t.attenuationColor=new Be().setRGB(r[0],r[1],r[2],Cn),Promise.all(s)}}class mw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_IOR}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);return n===null||(t.ior=n.ior!==void 0?n.ior:1.5,t.ior===0&&(t.ior=1e3)),Promise.resolve()}}class gw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_SPECULAR}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.specularIntensity=n.specularFactor!==void 0?n.specularFactor:1,n.specularTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularIntensityMap",n.specularTexture));const r=n.specularColorFactor||[1,1,1];return t.specularColor=new Be().setRGB(r[0],r[1],r[2],Cn),n.specularColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularColorMap",n.specularColorTexture,Ot)),Promise.all(s)}}class bw{constructor(e){this.parser=e,this.name=ct.EXT_MATERIALS_BUMP}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.bumpScale=n.bumpFactor!==void 0?n.bumpFactor:1,n.bumpTexture!==void 0&&s.push(this.parser.assignTexture(t,"bumpMap",n.bumpTexture)),Promise.all(s)}}class vw{constructor(e){this.parser=e,this.name=ct.KHR_MATERIALS_ANISOTROPY}getMaterialType(e){return Ut(this.parser,e,this.name)!==null?Sn:null}extendMaterialParams(e,t){const n=Ut(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.anisotropyStrength!==void 0&&(t.anisotropy=n.anisotropyStrength),n.anisotropyRotation!==void 0&&(t.anisotropyRotation=n.anisotropyRotation),n.anisotropyTexture!==void 0&&s.push(this.parser.assignTexture(t,"anisotropyMap",n.anisotropyTexture)),Promise.all(s)}}class _w{constructor(e){this.parser=e,this.name=ct.KHR_TEXTURE_BASISU}loadTexture(e){const t=this.parser,n=t.json,s=n.textures[e];if(!s.extensions||!s.extensions[this.name])return null;const r=s.extensions[this.name],a=t.options.ktx2Loader;if(!a){if(n.extensionsRequired&&n.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setKTX2Loader must be called before loading KTX2 textures");return null}return t.loadTextureImage(e,r.source,a)}}class xw{constructor(e){this.parser=e,this.name=ct.EXT_TEXTURE_WEBP}loadTexture(e){const t=this.name,n=this.parser,s=n.json,r=s.textures[e];if(!r.extensions||!r.extensions[t])return null;const a=r.extensions[t],o=s.images[a.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,a.source,l)}}class yw{constructor(e){this.parser=e,this.name=ct.EXT_TEXTURE_AVIF}loadTexture(e){const t=this.name,n=this.parser,s=n.json,r=s.textures[e];if(!r.extensions||!r.extensions[t])return null;const a=r.extensions[t],o=s.images[a.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,a.source,l)}}class yp{constructor(e,t){this.name=t,this.parser=e}loadBufferView(e){const t=this.parser.json,n=t.bufferViews[e];if(n.extensions&&n.extensions[this.name]){const s=n.extensions[this.name],r=this.parser.getDependency("buffer",s.buffer),a=this.parser.options.meshoptDecoder;if(!a||!a.supported){if(t.extensionsRequired&&t.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setMeshoptDecoder must be called before loading compressed files");return null}return r.then(function(o){const l=s.byteOffset||0,c=s.byteLength||0,h=s.count,u=s.byteStride,d=new Uint8Array(o,l,c);return a.decodeGltfBufferAsync?a.decodeGltfBufferAsync(h,u,d,s.mode,s.filter).then(function(f){return f.buffer}):a.ready.then(function(){const f=new ArrayBuffer(h*u);return a.decodeGltfBuffer(new Uint8Array(f),h,u,d,s.mode,s.filter),f})})}else return null}}class Sw{constructor(e){this.name=ct.EXT_MESH_GPU_INSTANCING,this.parser=e}createNodeMesh(e){const t=this.parser.json,n=t.nodes[e];if(!n.extensions||!n.extensions[this.name]||n.mesh===void 0)return null;const s=t.meshes[n.mesh];for(const c of s.primitives)if(c.mode!==Hn.TRIANGLES&&c.mode!==Hn.TRIANGLE_STRIP&&c.mode!==Hn.TRIANGLE_FAN&&c.mode!==void 0)return null;const a=n.extensions[this.name].attributes,o=[],l={};for(const c in a)o.push(this.parser.getDependency("accessor",a[c]).then(h=>(l[c]=h,l[c])));return o.length<1?null:(o.push(this.parser.createNodeMesh(e)),Promise.all(o).then(c=>{const h=c.pop(),u=h.isGroup?h.children:[h],d=c[0].count,f=[];for(const m of u){const b=new Ye,g=new D,p=new Qn,x=new D(1,1,1),y=new Lv(m.geometry,m.material,d);for(let M=0;M<d;M++)l.TRANSLATION&&g.fromBufferAttribute(l.TRANSLATION,M),l.ROTATION&&p.fromBufferAttribute(l.ROTATION,M),l.SCALE&&x.fromBufferAttribute(l.SCALE,M),y.setMatrixAt(M,b.compose(g,p,x));let v=null;for(const M in l)if(M==="_COLOR_0"){const w=l[M];y.instanceColor=new Tl(w.array,w.itemSize,w.normalized)}else if(M!=="TRANSLATION"&&M!=="ROTATION"&&M!=="SCALE"){if(v===null){const _=y.geometry;v=new Gt,v.name=_.name;for(const S in _.attributes)v.setAttribute(S,_.attributes[S]);for(const S in _.morphAttributes)v.morphAttributes[S]=_.morphAttributes[S];_.index!==null&&v.setIndex(_.index),v.morphTargetsRelative=_.morphTargetsRelative;for(const S of _.groups)v.addGroup(S.start,S.count,S.materialIndex);_.boundingBox!==null&&(v.boundingBox=_.boundingBox.clone()),_.boundingSphere!==null&&(v.boundingSphere=_.boundingSphere.clone()),v.drawRange.start=_.drawRange.start,v.drawRange.count=_.drawRange.count,v.userData=Object.assign({},_.userData),y.geometry=v}const w=l[M];v.setAttribute(M,new Tl(w.array,w.itemSize,w.normalized))}Ct.prototype.copy.call(y,m),this.parser.assignFinalMaterial(y),f.push(y)}return h.isGroup?(h.clear(),h.add(...f),h):f[0]}))}}const W0="glTF",ra=12,Sp={JSON:1313821514,BIN:5130562};class Mw{constructor(e){this.name=ct.KHR_BINARY_GLTF,this.content=null,this.body=null;const t=new DataView(e,0,ra),n=new TextDecoder;if(this.header={magic:n.decode(new Uint8Array(e.slice(0,4))),version:t.getUint32(4,!0),length:t.getUint32(8,!0)},this.header.magic!==W0)throw new Error("THREE.GLTFLoader: Unsupported glTF-Binary header.");if(this.header.version<2)throw new Error("THREE.GLTFLoader: Legacy binary file detected.");const s=this.header.length-ra,r=new DataView(e,ra);let a=0;for(;a<s;){const o=r.getUint32(a,!0);a+=4;const l=r.getUint32(a,!0);if(a+=4,l===Sp.JSON){const c=new Uint8Array(e,ra+a,o);this.content=n.decode(c)}else if(l===Sp.BIN){const c=ra+a;this.body=e.slice(c,c+o)}a+=o}if(this.content===null)throw new Error("THREE.GLTFLoader: JSON content not found.")}}class ww{constructor(e,t){if(!t)throw new Error("THREE.GLTFLoader: No DRACOLoader instance provided.");this.name=ct.KHR_DRACO_MESH_COMPRESSION,this.json=e,this.dracoLoader=t,this.dracoLoader.preload()}decodePrimitive(e,t){const n=this.json,s=this.dracoLoader,r=e.extensions[this.name].bufferView,a=e.extensions[this.name].attributes,o={},l={},c={};for(const h in a){const u=hu[h]||h.toLowerCase();o[u]=a[h]}for(const h in e.attributes){const u=hu[h]||h.toLowerCase();if(a[h]!==void 0){const d=n.accessors[e.attributes[h]],f=Tr[d.componentType];c[u]=f.name,l[u]=d.normalized===!0}}return t.getDependency("bufferView",r).then(function(h){return new Promise(function(u,d){s.decodeDracoFile(h,function(f){for(const m in f.attributes){const b=f.attributes[m],g=l[m];g!==void 0&&(b.normalized=g)}u(f)},o,c,Cn,d)})})}}class Tw{constructor(){this.name=ct.KHR_TEXTURE_TRANSFORM}extendTexture(e,t){if((t.texCoord===void 0||t.texCoord===e.channel)&&t.offset===void 0&&t.rotation===void 0&&t.scale===void 0)return e;if(e=e.clone(),t.texCoord!==void 0&&(e.channel=t.texCoord),t.offset!==void 0&&e.offset.fromArray(t.offset),t.rotation!==void 0&&(e.rotation=t.rotation),t.scale!==void 0&&e.repeat.fromArray(t.scale),t.rotation!==void 0){const n=Math.cos(e.rotation),s=Math.sin(e.rotation);e.matrix.set(e.repeat.x*n,e.repeat.y*s,e.offset.x,-e.repeat.x*s,e.repeat.y*n,e.offset.y,0,0,1),e.matrixAutoUpdate=!1}return e.needsUpdate=!0,e}}class Ew{constructor(){this.name=ct.KHR_MESH_QUANTIZATION}}class q0 extends zr{constructor(e,t,n,s){super(e,t,n,s)}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,r=e*s*3+s;for(let a=0;a!==s;a++)t[a]=n[r+a];return t}interpolate_(e,t,n,s){const r=this.resultBuffer,a=this.sampleValues,o=this.valueSize,l=o*2,c=o*3,h=s-t,u=(n-t)/h,d=u*u,f=d*u,m=e*c,b=m-c,g=-2*f+3*d,p=f-d,x=1-g,y=p-d+u;for(let v=0;v!==o;v++){const M=a[b+v+o],w=a[b+v+l]*h,_=a[m+v+o],S=a[m+v]*h;r[v]=x*M+y*w+g*_+p*S}return r}}const Aw=new Qn;class Rw extends q0{interpolate_(e,t,n,s){const r=super.interpolate_(e,t,n,s);return Aw.fromArray(r).normalize().toArray(r),r}}const Hn={POINTS:0,LINES:1,LINE_LOOP:2,LINE_STRIP:3,TRIANGLES:4,TRIANGLE_STRIP:5,TRIANGLE_FAN:6},Tr={5120:Int8Array,5121:Uint8Array,5122:Int16Array,5123:Uint16Array,5125:Uint32Array,5126:Float32Array},Mp={9728:zt,9729:Bt,9984:Bm,9985:sl,9986:fa,9987:ri},wp={33071:On,33648:ka,10497:Zn},Hc={SCALAR:1,VEC2:2,VEC3:3,VEC4:4,MAT2:4,MAT3:9,MAT4:16},hu={POSITION:"position",NORMAL:"normal",TANGENT:"tangent",TEXCOORD_0:"uv",TEXCOORD_1:"uv1",TEXCOORD_2:"uv2",TEXCOORD_3:"uv3",COLOR_0:"color",WEIGHTS_0:"skinWeight",JOINTS_0:"skinIndex"},is={scale:"scale",translation:"position",rotation:"quaternion",weights:"morphTargetInfluences"},Cw={CUBICSPLINE:void 0,LINEAR:Ga,STEP:za},Vc={OPAQUE:"OPAQUE",MASK:"MASK",BLEND:"BLEND"};function Pw(i){return i.DefaultMaterial===void 0&&(i.DefaultMaterial=new dn({color:16777215,emissive:0,metalness:1,roughness:1,transparent:!1,depthTest:!0,side:hs})),i.DefaultMaterial}function Ms(i,e,t){for(const n in t.extensions)i[n]===void 0&&(e.userData.gltfExtensions=e.userData.gltfExtensions||{},e.userData.gltfExtensions[n]=t.extensions[n])}function pi(i,e){e.extras!==void 0&&(typeof e.extras=="object"?Object.assign(i.userData,e.extras):console.warn("THREE.GLTFLoader: Ignoring primitive type .extras, "+e.extras))}function Lw(i,e,t){let n=!1,s=!1,r=!1;for(let c=0,h=e.length;c<h;c++){const u=e[c];if(u.POSITION!==void 0&&(n=!0),u.NORMAL!==void 0&&(s=!0),u.COLOR_0!==void 0&&(r=!0),n&&s&&r)break}if(!n&&!s&&!r)return Promise.resolve(i);const a=[],o=[],l=[];for(let c=0,h=e.length;c<h;c++){const u=e[c];if(n){const d=u.POSITION!==void 0?t.getDependency("accessor",u.POSITION):i.attributes.position;a.push(d)}if(s){const d=u.NORMAL!==void 0?t.getDependency("accessor",u.NORMAL):i.attributes.normal;o.push(d)}if(r){const d=u.COLOR_0!==void 0?t.getDependency("accessor",u.COLOR_0):i.attributes.color;l.push(d)}}return Promise.all([Promise.all(a),Promise.all(o),Promise.all(l)]).then(function(c){const h=c[0],u=c[1],d=c[2];return n&&(i.morphAttributes.position=h),s&&(i.morphAttributes.normal=u),r&&(i.morphAttributes.color=d),i.morphTargetsRelative=!0,i})}function Dw(i,e){if(i.updateMorphTargets(),e.weights!==void 0)for(let t=0,n=e.weights.length;t<n;t++)i.morphTargetInfluences[t]=e.weights[t];if(e.extras&&Array.isArray(e.extras.targetNames)){const t=e.extras.targetNames;if(i.morphTargetInfluences.length===t.length){i.morphTargetDictionary={};for(let n=0,s=t.length;n<s;n++)i.morphTargetDictionary[t[n]]=n}else console.warn("THREE.GLTFLoader: Invalid extras.targetNames length. Ignoring names.")}}function Nw(i){let e;const t=i.extensions&&i.extensions[ct.KHR_DRACO_MESH_COMPRESSION];if(t?e="draco:"+t.bufferView+":"+t.indices+":"+Wc(t.attributes):e=i.indices+":"+Wc(i.attributes)+":"+i.mode,i.targets!==void 0)for(let n=0,s=i.targets.length;n<s;n++)e+=":"+Wc(i.targets[n]);return e}function Wc(i){let e="";const t=Object.keys(i).sort();for(let n=0,s=t.length;n<s;n++)e+=t[n]+":"+i[t[n]]+";";return e}function uu(i){switch(i){case Int8Array:return 1/127;case Uint8Array:return 1/255;case Int16Array:return 1/32767;case Uint16Array:return 1/65535;default:throw new Error("THREE.GLTFLoader: Unsupported normalized accessor component type.")}}function Iw(i){return i.search(/\.jpe?g($|\?)/i)>0||i.search(/^data\:image\/jpeg/)===0?"image/jpeg":i.search(/\.webp($|\?)/i)>0||i.search(/^data\:image\/webp/)===0?"image/webp":i.search(/\.ktx2($|\?)/i)>0||i.search(/^data\:image\/ktx2/)===0?"image/ktx2":"image/png"}const Fw=new Ye;class Uw{constructor(e={},t={}){this.json=e,this.extensions={},this.plugins={},this.options=t,this.cache=new sw,this.associations=new Map,this.primitiveCache={},this.nodeCache={},this.meshCache={refs:{},uses:{}},this.cameraCache={refs:{},uses:{}},this.lightCache={refs:{},uses:{}},this.sourceCache={},this.textureCache={},this.nodeNamesUsed={};let n=!1,s=-1,r=!1,a=-1;if(typeof navigator<"u"&&typeof navigator.userAgent<"u"){const o=navigator.userAgent;n=/^((?!chrome|android).)*safari/i.test(o)===!0;const l=o.match(/Version\/(\d+)/);s=n&&l?parseInt(l[1],10):-1,r=o.indexOf("Firefox")>-1,a=r?o.match(/Firefox\/([0-9]+)\./)[1]:-1}typeof createImageBitmap>"u"||n&&s<17||r&&a<98?(this.textureLoader=new B_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)):(this.textureLoader=new V_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)),this.textureLoader.setCrossOrigin(this.options.crossOrigin),this.textureLoader.setWithCredentials(this.options.withCredentials),this.textureLoader.setRequestHeader(this.options.requestHeader),this.fileLoader=new td(this.options.manager),this.fileLoader.setPriority(this.options.priority),this.fileLoader.setCache(this.options.cache),this.fileLoader.setResponseType("arraybuffer"),(this.options.withCredentials||this.options.crossOrigin==="use-credentials")&&this.fileLoader.setWithCredentials(!0)}setExtensions(e){this.extensions=e}setPlugins(e){this.plugins=e}parse(e,t){const n=this,s=this.json,r=this.extensions;this.cache.removeAll(),this.nodeCache={},this._invokeAll(function(a){return a._markDefs&&a._markDefs()}),Promise.all(this._invokeAll(function(a){return a.beforeRoot&&a.beforeRoot()})).then(function(){return Promise.all([n.getDependencies("scene"),n.getDependencies("animation"),n.getDependencies("camera")])}).then(function(a){const o={scene:a[0][s.scene||0],scenes:a[0],animations:a[1],cameras:a[2],asset:s.asset,parser:n,userData:{}};return Ms(r,o,s),pi(o,s),Promise.all(n._invokeAll(function(l){return l.afterRoot&&l.afterRoot(o)})).then(function(){for(const l of o.scenes)l.updateMatrixWorld();e(o)})}).catch(t)}_markDefs(){const e=this.json.nodes||[],t=this.json.skins||[],n=this.json.meshes||[];for(let s=0,r=t.length;s<r;s++){const a=t[s].joints;for(let o=0,l=a.length;o<l;o++)e[a[o]].isBone=!0}for(let s=0,r=e.length;s<r;s++){const a=e[s];a.mesh!==void 0&&(this._addNodeRef(this.meshCache,a.mesh),a.skin!==void 0&&(n[a.mesh].isSkinnedMesh=!0)),a.camera!==void 0&&this._addNodeRef(this.cameraCache,a.camera)}}_addNodeRef(e,t){t!==void 0&&(e.refs[t]===void 0&&(e.refs[t]=e.uses[t]=0),e.refs[t]++)}_getNodeRef(e,t,n){if(e.refs[t]<=1)return n;const s=n.clone(),r=(a,o)=>{const l=this.associations.get(a);l!=null&&this.associations.set(o,l);for(const[c,h]of a.children.entries())r(h,o.children[c])};return r(n,s),s.name+="_instance_"+e.uses[t]++,s}_invokeOne(e){const t=Object.values(this.plugins);t.push(this);for(let n=0;n<t.length;n++){const s=e(t[n]);if(s)return s}return null}_invokeAll(e){const t=Object.values(this.plugins);t.unshift(this);const n=[];for(let s=0;s<t.length;s++){const r=e(t[s]);r&&n.push(r)}return n}getDependency(e,t){const n=e+":"+t;let s=this.cache.get(n);if(!s){switch(e){case"scene":s=this.loadScene(t);break;case"node":s=this._invokeOne(function(r){return r.loadNode&&r.loadNode(t)});break;case"mesh":s=this._invokeOne(function(r){return r.loadMesh&&r.loadMesh(t)});break;case"accessor":s=this.loadAccessor(t);break;case"bufferView":s=this._invokeOne(function(r){return r.loadBufferView&&r.loadBufferView(t)});break;case"buffer":s=this.loadBuffer(t);break;case"material":s=this._invokeOne(function(r){return r.loadMaterial&&r.loadMaterial(t)});break;case"texture":s=this._invokeOne(function(r){return r.loadTexture&&r.loadTexture(t)});break;case"skin":s=this.loadSkin(t);break;case"animation":s=this._invokeOne(function(r){return r.loadAnimation&&r.loadAnimation(t)});break;case"camera":s=this.loadCamera(t);break;default:if(s=this._invokeOne(function(r){return r!=this&&r.getDependency&&r.getDependency(e,t)}),!s)throw new Error("Unknown type: "+e);break}this.cache.add(n,s)}return s}getDependencies(e){let t=this.cache.get(e);if(!t){const n=this,s=this.json[e+(e==="mesh"?"es":"s")]||[];t=Promise.all(s.map(function(r,a){return n.getDependency(e,a)})),this.cache.add(e,t)}return t}loadBuffer(e){const t=this.json.buffers[e],n=this.fileLoader;if(t.type&&t.type!=="arraybuffer")throw new Error("THREE.GLTFLoader: "+t.type+" buffer type is not supported.");if(t.uri===void 0&&e===0)return Promise.resolve(this.extensions[ct.KHR_BINARY_GLTF].body);const s=this.options;return new Promise(function(r,a){n.load(Pa.resolveURL(t.uri,s.path),r,void 0,function(){a(new Error('THREE.GLTFLoader: Failed to load buffer "'+t.uri+'".'))})})}loadBufferView(e){const t=this.json.bufferViews[e];return this.getDependency("buffer",t.buffer).then(function(n){const s=t.byteLength||0,r=t.byteOffset||0;return n.slice(r,r+s)})}loadAccessor(e){const t=this,n=this.json,s=this.json.accessors[e];if(s.bufferView===void 0&&s.sparse===void 0){const a=Hc[s.type],o=Tr[s.componentType],l=s.normalized===!0,c=new o(s.count*a);return Promise.resolve(new Rn(c,a,l))}const r=[];return s.bufferView!==void 0?r.push(this.getDependency("bufferView",s.bufferView)):r.push(null),s.sparse!==void 0&&(r.push(this.getDependency("bufferView",s.sparse.indices.bufferView)),r.push(this.getDependency("bufferView",s.sparse.values.bufferView))),Promise.all(r).then(function(a){const o=a[0],l=Hc[s.type],c=Tr[s.componentType],h=c.BYTES_PER_ELEMENT,u=h*l,d=s.byteOffset||0,f=s.bufferView!==void 0?n.bufferViews[s.bufferView].byteStride:void 0,m=s.normalized===!0;let b,g;if(f&&f!==u){const p=Math.floor(d/f),x="InterleavedBuffer:"+s.bufferView+":"+s.componentType+":"+p+":"+s.count;let y=t.cache.get(x);y||(b=new c(o,p*f,s.count*f/h),y=new i0(b,f/h),t.cache.add(x,y)),g=new qa(y,l,d%f/h,m)}else o===null?b=new c(s.count*l):b=new c(o,d,s.count*l),g=new Rn(b,l,m);if(s.sparse!==void 0){const p=Hc.SCALAR,x=Tr[s.sparse.indices.componentType],y=s.sparse.indices.byteOffset||0,v=s.sparse.values.byteOffset||0,M=new x(a[1],y,s.sparse.count*p),w=new c(a[2],v,s.sparse.count*l);o!==null&&(g=new Rn(g.array.slice(),g.itemSize,g.normalized)),g.normalized=!1;for(let _=0,S=M.length;_<S;_++){const L=M[_];if(g.setX(L,w[_*l]),l>=2&&g.setY(L,w[_*l+1]),l>=3&&g.setZ(L,w[_*l+2]),l>=4&&g.setW(L,w[_*l+3]),l>=5)throw new Error("THREE.GLTFLoader: Unsupported itemSize in sparse BufferAttribute.")}g.normalized=m}return g})}loadTexture(e){const t=this.json,n=this.options,r=t.textures[e].source,a=t.images[r];let o=this.textureLoader;if(a.uri){const l=n.manager.getHandler(a.uri);l!==null&&(o=l)}return this.loadTextureImage(e,r,o)}loadTextureImage(e,t,n){const s=this,r=this.json,a=r.textures[e],o=r.images[t],l=(o.uri||o.bufferView)+":"+a.sampler;if(this.textureCache[l])return this.textureCache[l];const c=this.loadImageSource(t,n).then(function(h){h.flipY=!1,h.name=a.name||o.name||"",h.name===""&&typeof o.uri=="string"&&o.uri.startsWith("data:image/")===!1&&(h.name=o.uri);const d=(r.samplers||{})[a.sampler]||{};return h.magFilter=Mp[d.magFilter]||Bt,h.minFilter=Mp[d.minFilter]||ri,h.wrapS=wp[d.wrapS]||Zn,h.wrapT=wp[d.wrapT]||Zn,h.generateMipmaps=!h.isCompressedTexture&&h.minFilter!==zt&&h.minFilter!==Bt,s.associations.set(h,{textures:e}),h}).catch(function(){return null});return this.textureCache[l]=c,c}loadImageSource(e,t){const n=this,s=this.json,r=this.options;if(this.sourceCache[e]!==void 0)return this.sourceCache[e].then(d=>d.clone());const a=s.images[e],o=self.URL||self.webkitURL;let l=a.uri||"",c=!1,h;if(t.isKTX2Loader===!0&&a.bufferView!==void 0)h=n.getDependency("bufferView",a.bufferView).then(function(d){return new Promise(function(f,m){t.parse(d,f,m)})});else{if(a.bufferView!==void 0)l=n.getDependency("bufferView",a.bufferView).then(function(d){c=!0;const f=new Blob([d],{type:a.mimeType});return l=o.createObjectURL(f),l});else if(a.uri===void 0)throw new Error("THREE.GLTFLoader: Image "+e+" is missing URI and bufferView");h=Promise.resolve(l).then(function(d){return new Promise(function(f,m){let b=f;t.isImageBitmapLoader===!0&&(b=function(g){const p=new Wt(g);p.needsUpdate=!0,f(p)}),t.load(Pa.resolveURL(d,r.path),b,void 0,m)})})}const u=h.then(function(d){return c===!0&&o.revokeObjectURL(l),pi(d,a),d.userData.mimeType=a.mimeType||Iw(a.uri),d}).catch(function(d){throw console.error("THREE.GLTFLoader: Couldn't load texture",l),d});return this.sourceCache[e]=u,u}assignTexture(e,t,n,s){const r=this;return this.getDependency("texture",n.index).then(function(a){if(!a)return null;if(n.texCoord!==void 0&&n.texCoord>0&&(a=a.clone(),a.channel=n.texCoord),r.extensions[ct.KHR_TEXTURE_TRANSFORM]){const o=n.extensions!==void 0?n.extensions[ct.KHR_TEXTURE_TRANSFORM]:void 0;if(o){const l=r.associations.get(a);a=r.extensions[ct.KHR_TEXTURE_TRANSFORM].extendTexture(a,o),r.associations.set(a,l)}}return s!==void 0&&(a.colorSpace=s),e[t]=a,a})}assignFinalMaterial(e){const t=e.geometry;let n=e.material;const s=t.attributes.tangent===void 0,r=t.attributes.color!==void 0,a=t.attributes.normal===void 0;if(e.isPoints){const o="PointsMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new l0,Yn.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,l.sizeAttenuation=!1,this.cache.add(o,l)),n=l}else if(e.isLine){const o="LineBasicMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new o0,Yn.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,this.cache.add(o,l)),n=l}if(s||r||a){let o="ClonedMaterial:"+n.uuid+":";s&&(o+="derivative-tangents:"),r&&(o+="vertex-colors:"),a&&(o+="flat-shading:");let l=this.cache.get(o);l||(l=n.clone(),r&&(l.vertexColors=!0),a&&(l.flatShading=!0),s&&(l.normalScale&&(l.normalScale.y*=-1),l.clearcoatNormalScale&&(l.clearcoatNormalScale.y*=-1)),this.cache.add(o,l),this.associations.set(l,this.associations.get(n))),n=l}e.material=n}getMaterialType(){return dn}loadMaterial(e){const t=this,n=this.json,s=this.extensions,r=n.materials[e];let a;const o={},l=r.extensions||{},c=[];if(l[ct.KHR_MATERIALS_UNLIT]){const u=s[ct.KHR_MATERIALS_UNLIT];a=u.getMaterialType(),c.push(u.extendParams(o,r,t))}else{const u=r.pbrMetallicRoughness||{};if(o.color=new Be(1,1,1),o.opacity=1,Array.isArray(u.baseColorFactor)){const d=u.baseColorFactor;o.color.setRGB(d[0],d[1],d[2],Cn),o.opacity=d[3]}u.baseColorTexture!==void 0&&c.push(t.assignTexture(o,"map",u.baseColorTexture,Ot)),o.metalness=u.metallicFactor!==void 0?u.metallicFactor:1,o.roughness=u.roughnessFactor!==void 0?u.roughnessFactor:1,u.metallicRoughnessTexture!==void 0&&(c.push(t.assignTexture(o,"metalnessMap",u.metallicRoughnessTexture)),c.push(t.assignTexture(o,"roughnessMap",u.metallicRoughnessTexture))),a=this._invokeOne(function(d){return d.getMaterialType&&d.getMaterialType(e)}),c.push(Promise.all(this._invokeAll(function(d){return d.extendMaterialParams&&d.extendMaterialParams(e,o)})))}r.doubleSided===!0&&(o.side=Un);const h=r.alphaMode||Vc.OPAQUE;if(h===Vc.BLEND?(o.transparent=!0,o.depthWrite=!1):(o.transparent=!1,h===Vc.MASK&&(o.alphaTest=r.alphaCutoff!==void 0?r.alphaCutoff:.5)),r.normalTexture!==void 0&&a!==$n&&(c.push(t.assignTexture(o,"normalMap",r.normalTexture)),o.normalScale=new re(1,1),r.normalTexture.scale!==void 0)){const u=r.normalTexture.scale;o.normalScale.set(u,u)}if(r.occlusionTexture!==void 0&&a!==$n&&(c.push(t.assignTexture(o,"aoMap",r.occlusionTexture)),r.occlusionTexture.strength!==void 0&&(o.aoMapIntensity=r.occlusionTexture.strength)),r.emissiveFactor!==void 0&&a!==$n){const u=r.emissiveFactor;o.emissive=new Be().setRGB(u[0],u[1],u[2],Cn)}return r.emissiveTexture!==void 0&&a!==$n&&c.push(t.assignTexture(o,"emissiveMap",r.emissiveTexture,Ot)),Promise.all(c).then(function(){const u=new a(o);return r.name&&(u.name=r.name),pi(u,r),t.associations.set(u,{materials:e}),r.extensions&&Ms(s,u,r),u})}createUniqueName(e){const t=Et.sanitizeNodeName(e||"");return t in this.nodeNamesUsed?t+"_"+ ++this.nodeNamesUsed[t]:(this.nodeNamesUsed[t]=0,t)}loadGeometries(e){const t=this,n=this.extensions,s=this.primitiveCache;function r(o){return n[ct.KHR_DRACO_MESH_COMPRESSION].decodePrimitive(o,t).then(function(l){return Tp(l,o,t)})}const a=[];for(let o=0,l=e.length;o<l;o++){const c=e[o],h=Nw(c),u=s[h];if(u)a.push(u.promise);else{let d;c.extensions&&c.extensions[ct.KHR_DRACO_MESH_COMPRESSION]?d=r(c):d=Tp(new Gt,c,t),c.mode===Hn.TRIANGLE_STRIP?d=d.then(f=>xp(f,Xm)):c.mode===Hn.TRIANGLE_FAN&&(d=d.then(f=>xp(f,tu))),s[h]={primitive:c,promise:d},a.push(d)}}return Promise.all(a)}loadMesh(e){const t=this,n=this.json,s=this.extensions,r=n.meshes[e],a=r.primitives,o=[];for(let l=0,c=a.length;l<c;l++){const h=a[l].material===void 0?Pw(this.cache):this.getDependency("material",a[l].material);o.push(h)}return o.push(t.loadGeometries(a)),Promise.all(o).then(async function(l){const c=l.slice(0,l.length-1),h=l[l.length-1],u=[];for(let f=0,m=h.length;f<m;f++){const b=h[f],g=a[f];let p;const x=c[f];if(g.mode===Hn.TRIANGLES||g.mode===Hn.TRIANGLE_STRIP||g.mode===Hn.TRIANGLE_FAN||g.mode===void 0){const y=r.isSkinnedMesh===!0,v=b.hasAttribute("skinIndex")&&b.hasAttribute("skinWeight");y&&v===!1&&console.warn("THREE.GLTFLoader: Missing skinIndex or skinWeight attributes. Skinning disabled."),p=y&&v?new Rs(b,x):new ht(b,x),p.isSkinnedMesh===!0&&p.normalizeSkinWeights()}else if(g.mode===Hn.LINES)p=new Nv(b,x);else if(g.mode===Hn.LINE_STRIP)p=new Yu(b,x);else if(g.mode===Hn.LINE_LOOP)p=new Iv(b,x);else if(g.mode===Hn.POINTS)p=new c0(b,x);else throw new Error("THREE.GLTFLoader: Primitive mode unsupported: "+g.mode);Object.keys(p.geometry.morphAttributes).length>0&&Dw(p,r),p.name=t.createUniqueName(r.name||"mesh_"+e),pi(p,r),g.extensions&&Ms(s,p,g),t.assignFinalMaterial(p),u.push(p)}for(let f=0,m=u.length;f<m;f++)t.associations.set(u[f],{meshes:e,primitives:f});if(u.length===1)return r.extensions&&Ms(s,u[0],r),u[0];const d=new Kn;r.extensions&&Ms(s,d,r),t.associations.set(d,{meshes:e});for(let f=0,m=u.length;f<m;f++)d.add(u[f]);return d})}loadCamera(e){let t;const n=this.json.cameras[e],s=n[n.type];if(!s){console.warn("THREE.GLTFLoader: Missing camera parameters.");return}return n.type==="perspective"?t=new Tn(Wa.radToDeg(s.yfov),s.aspectRatio||1,s.znear||1,s.zfar||2e6):n.type==="orthographic"&&(t=new Xl(-s.xmag,s.xmag,s.ymag,-s.ymag,s.znear,s.zfar)),n.name&&(t.name=this.createUniqueName(n.name)),pi(t,n),Promise.resolve(t)}loadSkin(e){const t=this.json.skins[e],n=[];for(let s=0,r=t.joints.length;s<r;s++)n.push(this._loadNodeShallow(t.joints[s]));return t.inverseBindMatrices!==void 0?n.push(this.getDependency("accessor",t.inverseBindMatrices)):n.push(null),Promise.all(n).then(function(s){const r=s.pop(),a=s,o=[],l=[];for(let c=0,h=a.length;c<h;c++){const u=a[c];if(u){o.push(u);const d=new Ye;r!==null&&d.fromArray(r.array,c*16),l.push(d)}else console.warn('THREE.GLTFLoader: Joint "%s" could not be found.',t.joints[c])}return new Ku(o,l)})}loadAnimation(e){const t=this.json,n=this,s=t.animations[e],r=s.name?s.name:"animation_"+e,a=[],o=[],l=[],c=[],h=[];for(let u=0,d=s.channels.length;u<d;u++){const f=s.channels[u],m=s.samplers[f.sampler],b=f.target,g=b.node,p=s.parameters!==void 0?s.parameters[m.input]:m.input,x=s.parameters!==void 0?s.parameters[m.output]:m.output;b.node!==void 0&&(a.push(this.getDependency("node",g)),o.push(this.getDependency("accessor",p)),l.push(this.getDependency("accessor",x)),c.push(m),h.push(b))}return Promise.all([Promise.all(a),Promise.all(o),Promise.all(l),Promise.all(c),Promise.all(h)]).then(function(u){const d=u[0],f=u[1],m=u[2],b=u[3],g=u[4],p=[];for(let y=0,v=d.length;y<v;y++){const M=d[y],w=f[y],_=m[y],S=b[y],L=g[y];if(M===void 0)continue;M.updateMatrix&&M.updateMatrix();const A=n._createAnimationTracks(M,w,_,S,L);if(A)for(let R=0;R<A.length;R++)p.push(A[R])}const x=new L_(r,void 0,p);return pi(x,s),x})}createNodeMesh(e){const t=this.json,n=this,s=t.nodes[e];return s.mesh===void 0?null:n.getDependency("mesh",s.mesh).then(function(r){const a=n._getNodeRef(n.meshCache,s.mesh,r);return s.weights!==void 0&&a.traverse(function(o){if(o.isMesh)for(let l=0,c=s.weights.length;l<c;l++)o.morphTargetInfluences[l]=s.weights[l]}),a})}loadNode(e){const t=this.json,n=this,s=t.nodes[e],r=n._loadNodeShallow(e),a=[],o=s.children||[];for(let c=0,h=o.length;c<h;c++)a.push(n.getDependency("node",o[c]));const l=s.skin===void 0?Promise.resolve(null):n.getDependency("skin",s.skin);return Promise.all([r,Promise.all(a),l]).then(function(c){const h=c[0],u=c[1],d=c[2];d!==null&&h.traverse(function(f){f.isSkinnedMesh&&f.bind(d,Fw)});for(let f=0,m=u.length;f<m;f++)h.add(u[f]);if(h.userData.pivot!==void 0&&u.length>0){const f=h.userData.pivot,m=u[0];h.pivot=new D().fromArray(f),h.position.x-=f[0],h.position.y-=f[1],h.position.z-=f[2],m.position.set(0,0,0),delete h.userData.pivot}return h})}_loadNodeShallow(e){const t=this.json,n=this.extensions,s=this;if(this.nodeCache[e]!==void 0)return this.nodeCache[e];const r=t.nodes[e],a=r.name?s.createUniqueName(r.name):"",o=[],l=s._invokeOne(function(c){return c.createNodeMesh&&c.createNodeMesh(e)});return l&&o.push(l),r.camera!==void 0&&o.push(s.getDependency("camera",r.camera).then(function(c){return s._getNodeRef(s.cameraCache,r.camera,c)})),s._invokeAll(function(c){return c.createNodeAttachment&&c.createNodeAttachment(e)}).forEach(function(c){o.push(c)}),this.nodeCache[e]=Promise.all(o).then(function(c){let h;if(r.isBone===!0?h=new a0:c.length>1?h=new Kn:c.length===1?h=c[0]:h=new Ct,h!==c[0])for(let u=0,d=c.length;u<d;u++)h.add(c[u]);if(r.name&&(h.userData.name=r.name,h.name=a),pi(h,r),r.extensions&&Ms(n,h,r),r.matrix!==void 0){const u=new Ye;u.fromArray(r.matrix),h.applyMatrix4(u)}else r.translation!==void 0&&h.position.fromArray(r.translation),r.rotation!==void 0&&h.quaternion.fromArray(r.rotation),r.scale!==void 0&&h.scale.fromArray(r.scale);if(!s.associations.has(h))s.associations.set(h,{});else if(r.mesh!==void 0&&s.meshCache.refs[r.mesh]>1){const u=s.associations.get(h);s.associations.set(h,{...u})}return s.associations.get(h).nodes=e,h}),this.nodeCache[e]}loadScene(e){const t=this.extensions,n=this.json.scenes[e],s=this,r=new Kn;n.name&&(r.name=s.createUniqueName(n.name)),pi(r,n),n.extensions&&Ms(t,r,n);const a=n.nodes||[],o=[];for(let l=0,c=a.length;l<c;l++)o.push(s.getDependency("node",a[l]));return Promise.all(o).then(function(l){for(let h=0,u=l.length;h<u;h++){const d=l[h];d.parent!==null?r.add(iw(d)):r.add(d)}const c=h=>{const u=new Map;for(const[d,f]of s.associations)(d instanceof Yn||d instanceof Wt)&&u.set(d,f);return h.traverse(d=>{const f=s.associations.get(d);f!=null&&u.set(d,f)}),u};return s.associations=c(r),r})}_createAnimationTracks(e,t,n,s,r){const a=[],o=e.name?e.name:e.uuid,l=[];function c(f){f.morphTargetInfluences&&l.push(f.name?f.name:f.uuid)}is[r.path]===is.weights?(c(e),e.isGroup&&e.children.forEach(c)):l.push(o);let h;switch(is[r.path]){case is.weights:h=Ja;break;case is.rotation:h=Za;break;case is.translation:case is.scale:h=Rl;break;default:switch(n.itemSize){case 1:h=Ja;break;case 2:case 3:default:h=Rl;break}break}const u=s.interpolation!==void 0?Cw[s.interpolation]:Ga,d=this._getArrayFromAccessor(n);for(let f=0,m=l.length;f<m;f++){const b=new h(l[f]+"."+is[r.path],t.array,d,u);s.interpolation==="CUBICSPLINE"&&this._createCubicSplineTrackInterpolant(b),a.push(b)}return a}_getArrayFromAccessor(e){let t=e.array;if(e.normalized){const n=uu(t.constructor),s=new Float32Array(t.length);for(let r=0,a=t.length;r<a;r++)s[r]=t[r]*n;t=s}return t}_createCubicSplineTrackInterpolant(e){e.createInterpolant=function(n){const s=this instanceof Za?Rw:q0;return new s(this.times,this.values,this.getValueSize()/3,n)},e.createInterpolant.isInterpolantFactoryMethodGLTFCubicSpline=!0}}function Ow(i,e,t){const n=e.attributes,s=new Bn;if(n.POSITION!==void 0){const o=t.json.accessors[n.POSITION],l=o.min,c=o.max;if(l!==void 0&&c!==void 0){if(s.set(new D(l[0],l[1],l[2]),new D(c[0],c[1],c[2])),o.normalized){const h=uu(Tr[o.componentType]);s.min.multiplyScalar(h),s.max.multiplyScalar(h)}}else{console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.");return}}else return;const r=e.targets;if(r!==void 0){const o=new D,l=new D;for(let c=0,h=r.length;c<h;c++){const u=r[c];if(u.POSITION!==void 0){const d=t.json.accessors[u.POSITION],f=d.min,m=d.max;if(f!==void 0&&m!==void 0){if(l.setX(Math.max(Math.abs(f[0]),Math.abs(m[0]))),l.setY(Math.max(Math.abs(f[1]),Math.abs(m[1]))),l.setZ(Math.max(Math.abs(f[2]),Math.abs(m[2]))),d.normalized){const b=uu(Tr[d.componentType]);l.multiplyScalar(b)}o.max(l)}else console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.")}}s.expandByVector(o)}i.boundingBox=s;const a=new Ti;s.getCenter(a.center),a.radius=s.min.distanceTo(s.max)/2,i.boundingSphere=a}function Tp(i,e,t){const n=e.attributes,s=[];function r(a,o){return t.getDependency("accessor",a).then(function(l){i.setAttribute(o,l)})}for(const a in n){const o=hu[a]||a.toLowerCase();o in i.attributes||s.push(r(n[a],o))}if(e.indices!==void 0&&!i.index){const a=t.getDependency("accessor",e.indices).then(function(o){i.setIndex(o)});s.push(a)}return ut.workingColorSpace!==Cn&&"COLOR_0"in n&&console.warn(`THREE.GLTFLoader: Converting vertex colors from "srgb-linear" to "${ut.workingColorSpace}" not supported.`),pi(i,e),Ow(i,e,t),Promise.all(s).then(function(){return e.targets!==void 0?Lw(i,e.targets,t):i})}class Ep extends k_{constructor(e){super(e),this.type=$t}parse(e){const a=function(S,L){switch(S){case 1:throw new Error("THREE.HDRLoader: Read Error: "+(L||""));case 2:throw new Error("THREE.HDRLoader: Write Error: "+(L||""));case 3:throw new Error("THREE.HDRLoader: Bad File Format: "+(L||""));default:case 4:throw new Error("THREE.HDRLoader: Memory Error: "+(L||""))}},u=function(S,L,A){L=L||1024;let N=S.pos,I=-1,C=0,U="",B=String.fromCharCode.apply(null,new Uint16Array(S.subarray(N,N+128)));for(;0>(I=B.indexOf(`
`))&&C<L&&N<S.byteLength;)U+=B,C+=B.length,N+=128,B=String.fromCharCode.apply(null,new Uint16Array(S.subarray(N,N+128)));return-1<I?(S.pos+=C+I+1,U+B.slice(0,I)):!1},d=function(S){const L=/^#\?(\S+)/,A=/^\s*GAMMA\s*=\s*(\d+(\.\d+)?)\s*$/,R=/^\s*EXPOSURE\s*=\s*(\d+(\.\d+)?)\s*$/,N=/^\s*FORMAT=(\S+)\s*$/,I=/^\s*\-Y\s+(\d+)\s+\+X\s+(\d+)\s*$/,C={valid:0,string:"",comments:"",programtype:"RGBE",format:"",gamma:1,exposure:1,width:0,height:0};let U,B;for((S.pos>=S.byteLength||!(U=u(S)))&&a(1,"no header found"),(B=U.match(L))||a(3,"bad initial token"),C.valid|=1,C.programtype=B[1],C.string+=U+`
`;U=u(S),U!==!1;){if(C.string+=U+`
`,U.charAt(0)==="#"){C.comments+=U+`
`;continue}if((B=U.match(A))&&(C.gamma=parseFloat(B[1])),(B=U.match(R))&&(C.exposure=parseFloat(B[1])),(B=U.match(N))&&(C.valid|=2,C.format=B[1]),(B=U.match(I))&&(C.valid|=4,C.height=parseInt(B[1],10),C.width=parseInt(B[2],10)),C.valid&2&&C.valid&4)break}return C.valid&2||a(3,"missing format specifier"),C.valid&4||a(3,"missing image size specifier"),C},f=function(S,L,A){const R=L;if(R<8||R>32767||S[0]!==2||S[1]!==2||S[2]&128)return new Uint8Array(S);R!==(S[2]<<8|S[3])&&a(3,"wrong scanline width");const N=new Uint8Array(4*L*A);N.length||a(4,"unable to allocate buffer space");let I=0,C=0;const U=4*R,B=new Uint8Array(4),H=new Uint8Array(U);let J=A;for(;J>0&&C<S.byteLength;){C+4>S.byteLength&&a(1),B[0]=S[C++],B[1]=S[C++],B[2]=S[C++],B[3]=S[C++],(B[0]!=2||B[1]!=2||(B[2]<<8|B[3])!=R)&&a(3,"bad rgbe scanline format");let G=0,j;for(;G<U&&C<S.byteLength;){j=S[C++];const pe=j>128;if(pe&&(j-=128),(j===0||G+j>U)&&a(3,"bad scanline data"),pe){const he=S[C++];for(let V=0;V<j;V++)H[G++]=he}else H.set(S.subarray(C,C+j),G),G+=j,C+=j}const Y=R;for(let pe=0;pe<Y;pe++){let he=0;N[I]=H[pe+he],he+=R,N[I+1]=H[pe+he],he+=R,N[I+2]=H[pe+he],he+=R,N[I+3]=H[pe+he],I+=4}J--}return N},m=function(S,L,A,R){const N=S[L+3],I=Math.pow(2,N-128)/255;A[R+0]=S[L+0]*I,A[R+1]=S[L+1]*I,A[R+2]=S[L+2]*I,A[R+3]=1},b=function(S,L,A,R){const N=S[L+3],I=Math.pow(2,N-128)/255;A[R+0]=mo.toHalfFloat(Math.min(S[L+0]*I,65504)),A[R+1]=mo.toHalfFloat(Math.min(S[L+1]*I,65504)),A[R+2]=mo.toHalfFloat(Math.min(S[L+2]*I,65504)),A[R+3]=mo.toHalfFloat(1)},g=new Uint8Array(e);g.pos=0;const p=d(g),x=p.width,y=p.height,v=f(g.subarray(g.pos),x,y);let M,w,_;switch(this.type){case An:_=v.length/4;const S=new Float32Array(_*4);for(let A=0;A<_;A++)m(v,A*4,S,A*4);M=S,w=An;break;case $t:_=v.length/4;const L=new Uint16Array(_*4);for(let A=0;A<_;A++)b(v,A*4,L,A*4);M=L,w=$t;break;default:throw new Error("THREE.HDRLoader: Unsupported type: "+this.type)}return{width:x,height:y,data:M,header:p.string,gamma:p.gamma,exposure:p.exposure,type:w,colorSpace:Cn,minFilter:Bt,magFilter:Bt,generateMipmaps:!1,flipY:!0}}setDataType(e){return this.type=e,this}}class kw{previous=0;slow=0;fast=0;sample(e,t,n,s=0){const r=e-this.previous;if(this.previous=e,r<=0||r>500)return this.fast=this.slow=0,n;const a=r/(1+s);return this.slow=t>24||a>24?this.slow+r:0,this.fast=t<9&&a<24?this.fast+r:0,this.slow>=2e3?(this.slow=0,n==="high"?"medium":"low"):this.fast>=5e3?(this.fast=0,n==="low"?"medium":"high"):n}}const Er={uniforms:{tDiffuse:{value:null},opacity:{value:1}},vertexShader:`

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


		}`},Bw={uniforms:{tDiffuse:{value:null},luminosityThreshold:{value:1},smoothWidth:{value:1},defaultColor:{value:new Be(0)},defaultOpacity:{value:0}},vertexShader:`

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

		}`};class Ur extends ld{constructor(e,t=1,n,s){super(),this.strength=t,this.radius=n,this.threshold=s,this.resolution=e!==void 0?new re(e.x,e.y):new re(256,256),this.clearColor=new Be(0,0,0),this.needsSwap=!1,this.renderTargetsHorizontal=[],this.renderTargetsVertical=[],this.nMips=5;let r=Math.round(this.resolution.x/2),a=Math.round(this.resolution.y/2);this.renderTargetBright=new yn(r,a,{type:$t,depthBuffer:!1}),this.renderTargetBright.texture.name="UnrealBloomPass.bright",this.renderTargetBright.texture.generateMipmaps=!1;for(let h=0;h<this.nMips;h++){const u=new yn(r,a,{type:$t,depthBuffer:!1});u.texture.name="UnrealBloomPass.h"+h,u.texture.generateMipmaps=!1,this.renderTargetsHorizontal.push(u);const d=new yn(r,a,{type:$t,depthBuffer:!1});d.texture.name="UnrealBloomPass.v"+h,d.texture.generateMipmaps=!1,this.renderTargetsVertical.push(d),r=Math.round(r/2),a=Math.round(a/2)}const o=Bw;this.highPassUniforms=Vi.clone(o.uniforms),this.highPassUniforms.luminosityThreshold.value=s,this.highPassUniforms.smoothWidth.value=.01,this.materialHighPassFilter=new kt({uniforms:this.highPassUniforms,vertexShader:o.vertexShader,fragmentShader:o.fragmentShader}),this.separableBlurMaterials=[];const l=[6,10,14,18,22];r=Math.round(this.resolution.x/2),a=Math.round(this.resolution.y/2);for(let h=0;h<this.nMips;h++)this.separableBlurMaterials.push(this._getSeparableBlurMaterial(l[h])),this.separableBlurMaterials[h].uniforms.invSize.value=new re(1/r,1/a),r=Math.round(r/2),a=Math.round(a/2);this.compositeMaterial=this._getCompositeMaterial(this.nMips),this.compositeMaterial.uniforms.blurTexture1.value=this.renderTargetsVertical[0].texture,this.compositeMaterial.uniforms.blurTexture2.value=this.renderTargetsVertical[1].texture,this.compositeMaterial.uniforms.blurTexture3.value=this.renderTargetsVertical[2].texture,this.compositeMaterial.uniforms.blurTexture4.value=this.renderTargetsVertical[3].texture,this.compositeMaterial.uniforms.blurTexture5.value=this.renderTargetsVertical[4].texture,this.compositeMaterial.uniforms.bloomStrength.value=t,this.compositeMaterial.uniforms.bloomRadius.value=.1;const c=[1,.8,.6,.4,.2];this.compositeMaterial.uniforms.bloomFactors.value=c,this.bloomTintColors=[new D(1,1,1),new D(1,1,1),new D(1,1,1),new D(1,1,1),new D(1,1,1)],this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,this.copyUniforms=Vi.clone(Er.uniforms),this.blendMaterial=new kt({uniforms:this.copyUniforms,vertexShader:Er.vertexShader,fragmentShader:Er.fragmentShader,premultipliedAlpha:!0,blending:Ia,depthTest:!1,depthWrite:!1,transparent:!0}),this._oldClearColor=new Be,this._oldClearAlpha=1,this._basic=new $n,this._fsQuad=new cd(null)}dispose(){for(let e=0;e<this.renderTargetsHorizontal.length;e++)this.renderTargetsHorizontal[e].dispose();for(let e=0;e<this.renderTargetsVertical.length;e++)this.renderTargetsVertical[e].dispose();this.renderTargetBright.dispose();for(let e=0;e<this.separableBlurMaterials.length;e++)this.separableBlurMaterials[e].dispose();this.compositeMaterial.dispose(),this.blendMaterial.dispose(),this._basic.dispose(),this._fsQuad.dispose()}setSize(e,t){let n=Math.round(e/2),s=Math.round(t/2);this.renderTargetBright.setSize(n,s);for(let r=0;r<this.nMips;r++)this.renderTargetsHorizontal[r].setSize(n,s),this.renderTargetsVertical[r].setSize(n,s),this.separableBlurMaterials[r].uniforms.invSize.value=new re(1/n,1/s),n=Math.round(n/2),s=Math.round(s/2)}render(e,t,n,s,r){e.getClearColor(this._oldClearColor),this._oldClearAlpha=e.getClearAlpha();const a=e.autoClear;e.autoClear=!1,e.setClearColor(this.clearColor,0),r&&e.state.buffers.stencil.setTest(!1),this.renderToScreen&&(this._fsQuad.material=this._basic,this._basic.map=n.texture,e.setRenderTarget(null),e.clear(),this._fsQuad.render(e)),this.highPassUniforms.tDiffuse.value=n.texture,this.highPassUniforms.luminosityThreshold.value=this.threshold,this._fsQuad.material=this.materialHighPassFilter,e.setRenderTarget(this.renderTargetBright),e.clear(),this._fsQuad.render(e);let o=this.renderTargetBright;for(let l=0;l<this.nMips;l++)this._fsQuad.material=this.separableBlurMaterials[l],this.separableBlurMaterials[l].uniforms.colorTexture.value=o.texture,this.separableBlurMaterials[l].uniforms.direction.value=Ur.BlurDirectionX,e.setRenderTarget(this.renderTargetsHorizontal[l]),e.clear(),this._fsQuad.render(e),this.separableBlurMaterials[l].uniforms.colorTexture.value=this.renderTargetsHorizontal[l].texture,this.separableBlurMaterials[l].uniforms.direction.value=Ur.BlurDirectionY,e.setRenderTarget(this.renderTargetsVertical[l]),e.clear(),this._fsQuad.render(e),o=this.renderTargetsVertical[l];this._fsQuad.material=this.compositeMaterial,this.compositeMaterial.uniforms.bloomStrength.value=this.strength,this.compositeMaterial.uniforms.bloomRadius.value=this.radius,this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,e.setRenderTarget(this.renderTargetsHorizontal[0]),e.clear(),this._fsQuad.render(e),this._fsQuad.material=this.blendMaterial,this.copyUniforms.tDiffuse.value=this.renderTargetsHorizontal[0].texture,r&&e.state.buffers.stencil.setTest(!0),this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(n),this._fsQuad.render(e)),e.setClearColor(this._oldClearColor,this._oldClearAlpha),e.autoClear=a}_getSeparableBlurMaterial(e){const t=[],n=e/3;for(let a=0;a<e;a++)t.push(.39894*Math.exp(-.5*a*a/(n*n))/n);const s=[],r=[];for(let a=1;a<e;a+=2){const o=t[a],l=a+1<e?t[a+1]:0,c=o+l;s.push((a*o+(a+1)*l)/c),r.push(c)}return new kt({defines:{KERNEL_PAIRS:s.length},uniforms:{colorTexture:{value:null},invSize:{value:new re(.5,.5)},direction:{value:new re(.5,.5)},centerWeight:{value:t[0]},gaussianOffsets:{value:s},gaussianWeights:{value:r}},vertexShader:`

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

				}`})}_getCompositeMaterial(e){return new kt({defines:{NUM_MIPS:e},uniforms:{blurTexture1:{value:null},blurTexture2:{value:null},blurTexture3:{value:null},blurTexture4:{value:null},blurTexture5:{value:null},bloomStrength:{value:1},bloomFactors:{value:null},bloomTintColors:{value:null},bloomRadius:{value:0}},vertexShader:`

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

				}`})}}Ur.BlurDirectionX=new re(1,0);Ur.BlurDirectionY=new re(0,1);const Ho={defines:{PERSPECTIVE_CAMERA:1,SAMPLES:16,NORMAL_VECTOR_TYPE:1,SCREEN_SPACE_RADIUS:0,SCREEN_SPACE_RADIUS_SCALE:100,SCENE_CLIP_BOX:0},uniforms:{tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new re},cameraNear:{value:null},cameraFar:{value:null},cameraProjectionMatrix:{value:new Ye},cameraProjectionMatrixInverse:{value:new Ye},cameraWorldMatrix:{value:new Ye},radius:{value:.25},distanceExponent:{value:1},thickness:{value:1},distanceFallOff:{value:1},scale:{value:1},sceneBoxMin:{value:new D(-1,-1,-1)},sceneBoxMax:{value:new D(1,1,1)}},vertexShader:`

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
		}`},Vo={defines:{PERSPECTIVE_CAMERA:1},uniforms:{tDepth:{value:null},cameraNear:{value:null},cameraFar:{value:null}},vertexShader:`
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

		}`},qc={uniforms:{tDiffuse:{value:null},intensity:{value:1}},vertexShader:`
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
		}`};function zw(i=5){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=Gw(e),n=t.length,s=new Uint8Array(n*4);for(let a=0;a<n;++a){const o=t[a],l=2*Math.PI*o/n,c=new D(Math.cos(l),Math.sin(l),0).normalize();s[a*4]=(c.x*.5+.5)*255,s[a*4+1]=(c.y*.5+.5)*255,s[a*4+2]=127,s[a*4+3]=255}const r=new Bs(s,e,e);return r.wrapS=Zn,r.wrapT=Zn,r.needsUpdate=!0,r}function Gw(i){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=e*e,n=Array(t).fill(0);let s=Math.floor(e/2),r=e-1;for(let a=1;a<=t;){if(s===-1&&r===e?(r=e-2,s=0):(r===e&&(r=0),s<0&&(s=e-1)),n[s*e+r]!==0){r-=2,s++;continue}else n[s*e+r]=a++;r++,s--}return n}const Wo={defines:{SAMPLES:16,SAMPLE_VECTORS:X0(16,2,1),NORMAL_VECTOR_TYPE:1},uniforms:{tDiffuse:{value:null},tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new re},cameraProjectionMatrixInverse:{value:new Ye},lumaPhi:{value:5},depthPhi:{value:5},normalPhi:{value:5},radius:{value:4},index:{value:0}},vertexShader:`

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
		}`};function X0(i,e,t){const n=Hw(i,e,t);let s="vec3[SAMPLES](";for(let r=0;r<i;r++){const a=n[r];s+=`vec3(${a.x}, ${a.y}, ${a.z})${r<i-1?",":")"}`}return s}function Hw(i,e,t){const n=[];for(let s=0;s<i;s++){const r=2*Math.PI*e*s/i,a=Math.pow(s/(i-1),t);n.push(new D(Math.cos(r),Math.sin(r),a))}return n}class Vw{constructor(e=Math){this.grad3=[[1,1,0],[-1,1,0],[1,-1,0],[-1,-1,0],[1,0,1],[-1,0,1],[1,0,-1],[-1,0,-1],[0,1,1],[0,-1,1],[0,1,-1],[0,-1,-1]],this.grad4=[[0,1,1,1],[0,1,1,-1],[0,1,-1,1],[0,1,-1,-1],[0,-1,1,1],[0,-1,1,-1],[0,-1,-1,1],[0,-1,-1,-1],[1,0,1,1],[1,0,1,-1],[1,0,-1,1],[1,0,-1,-1],[-1,0,1,1],[-1,0,1,-1],[-1,0,-1,1],[-1,0,-1,-1],[1,1,0,1],[1,1,0,-1],[1,-1,0,1],[1,-1,0,-1],[-1,1,0,1],[-1,1,0,-1],[-1,-1,0,1],[-1,-1,0,-1],[1,1,1,0],[1,1,-1,0],[1,-1,1,0],[1,-1,-1,0],[-1,1,1,0],[-1,1,-1,0],[-1,-1,1,0],[-1,-1,-1,0]],this.p=[];for(let t=0;t<256;t++)this.p[t]=Math.floor(e.random()*256);this.perm=[];for(let t=0;t<512;t++)this.perm[t]=this.p[t&255];this.simplex=[[0,1,2,3],[0,1,3,2],[0,0,0,0],[0,2,3,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,3,0],[0,2,1,3],[0,0,0,0],[0,3,1,2],[0,3,2,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,3,2,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,0,3],[0,0,0,0],[1,3,0,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,3,0,1],[2,3,1,0],[1,0,2,3],[1,0,3,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,3,1],[0,0,0,0],[2,1,3,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,1,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,0,1,2],[3,0,2,1],[0,0,0,0],[3,1,2,0],[2,1,0,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,1,0,2],[0,0,0,0],[3,2,0,1],[3,2,1,0]]}noise(e,t){let n,s,r;const a=.5*(Math.sqrt(3)-1),o=(e+t)*a,l=Math.floor(e+o),c=Math.floor(t+o),h=(3-Math.sqrt(3))/6,u=(l+c)*h,d=l-u,f=c-u,m=e-d,b=t-f;let g,p;m>b?(g=1,p=0):(g=0,p=1);const x=m-g+h,y=b-p+h,v=m-1+2*h,M=b-1+2*h,w=l&255,_=c&255,S=this.perm[w+this.perm[_]]%12,L=this.perm[w+g+this.perm[_+p]]%12,A=this.perm[w+1+this.perm[_+1]]%12;let R=.5-m*m-b*b;R<0?n=0:(R*=R,n=R*R*this._dot(this.grad3[S],m,b));let N=.5-x*x-y*y;N<0?s=0:(N*=N,s=N*N*this._dot(this.grad3[L],x,y));let I=.5-v*v-M*M;return I<0?r=0:(I*=I,r=I*I*this._dot(this.grad3[A],v,M)),70*(n+s+r)}noise3d(e,t,n){let s,r,a,o;const c=(e+t+n)*.3333333333333333,h=Math.floor(e+c),u=Math.floor(t+c),d=Math.floor(n+c),f=1/6,m=(h+u+d)*f,b=h-m,g=u-m,p=d-m,x=e-b,y=t-g,v=n-p;let M,w,_,S,L,A;x>=y?y>=v?(M=1,w=0,_=0,S=1,L=1,A=0):x>=v?(M=1,w=0,_=0,S=1,L=0,A=1):(M=0,w=0,_=1,S=1,L=0,A=1):y<v?(M=0,w=0,_=1,S=0,L=1,A=1):x<v?(M=0,w=1,_=0,S=0,L=1,A=1):(M=0,w=1,_=0,S=1,L=1,A=0);const R=x-M+f,N=y-w+f,I=v-_+f,C=x-S+2*f,U=y-L+2*f,B=v-A+2*f,H=x-1+3*f,J=y-1+3*f,G=v-1+3*f,j=h&255,Y=u&255,pe=d&255,he=this.perm[j+this.perm[Y+this.perm[pe]]]%12,V=this.perm[j+M+this.perm[Y+w+this.perm[pe+_]]]%12,ce=this.perm[j+S+this.perm[Y+L+this.perm[pe+A]]]%12,Me=this.perm[j+1+this.perm[Y+1+this.perm[pe+1]]]%12;let Re=.6-x*x-y*y-v*v;Re<0?s=0:(Re*=Re,s=Re*Re*this._dot3(this.grad3[he],x,y,v));let de=.6-R*R-N*N-I*I;de<0?r=0:(de*=de,r=de*de*this._dot3(this.grad3[V],R,N,I));let me=.6-C*C-U*U-B*B;me<0?a=0:(me*=me,a=me*me*this._dot3(this.grad3[ce],C,U,B));let te=.6-H*H-J*J-G*G;return te<0?o=0:(te*=te,o=te*te*this._dot3(this.grad3[Me],H,J,G)),32*(s+r+a+o)}noise4d(e,t,n,s){const r=this.grad4,a=this.simplex,o=this.perm,l=(Math.sqrt(5)-1)/4,c=(5-Math.sqrt(5))/20;let h,u,d,f,m;const b=(e+t+n+s)*l,g=Math.floor(e+b),p=Math.floor(t+b),x=Math.floor(n+b),y=Math.floor(s+b),v=(g+p+x+y)*c,M=g-v,w=p-v,_=x-v,S=y-v,L=e-M,A=t-w,R=n-_,N=s-S,I=L>A?32:0,C=L>R?16:0,U=A>R?8:0,B=L>N?4:0,H=A>N?2:0,J=R>N?1:0,G=I+C+U+B+H+J,j=a[G][0]>=3?1:0,Y=a[G][1]>=3?1:0,pe=a[G][2]>=3?1:0,he=a[G][3]>=3?1:0,V=a[G][0]>=2?1:0,ce=a[G][1]>=2?1:0,Me=a[G][2]>=2?1:0,Re=a[G][3]>=2?1:0,de=a[G][0]>=1?1:0,me=a[G][1]>=1?1:0,te=a[G][2]>=1?1:0,se=a[G][3]>=1?1:0,le=L-j+c,De=A-Y+c,$=R-pe+c,ae=N-he+c,oe=L-V+2*c,_e=A-ce+2*c,ue=R-Me+2*c,je=N-Re+2*c,Ie=L-de+3*c,Ze=A-me+3*c,tt=R-te+3*c,lt=N-se+3*c,O=L-1+4*c,mt=A-1+4*c,Je=R-1+4*c,gt=N-1+4*c,ye=g&255,At=p&255,ze=x&255,Xe=y&255,P=o[ye+o[At+o[ze+o[Xe]]]]%32,T=o[ye+j+o[At+Y+o[ze+pe+o[Xe+he]]]]%32,W=o[ye+V+o[At+ce+o[ze+Me+o[Xe+Re]]]]%32,fe=o[ye+de+o[At+me+o[ze+te+o[Xe+se]]]]%32,ie=o[ye+1+o[At+1+o[ze+1+o[Xe+1]]]]%32;let be=.6-L*L-A*A-R*R-N*N;be<0?h=0:(be*=be,h=be*be*this._dot4(r[P],L,A,R,N));let Se=.6-le*le-De*De-$*$-ae*ae;Se<0?u=0:(Se*=Se,u=Se*Se*this._dot4(r[T],le,De,$,ae));let Z=.6-oe*oe-_e*_e-ue*ue-je*je;Z<0?d=0:(Z*=Z,d=Z*Z*this._dot4(r[W],oe,_e,ue,je));let ee=.6-Ie*Ie-Ze*Ze-tt*tt-lt*lt;ee<0?f=0:(ee*=ee,f=ee*ee*this._dot4(r[fe],Ie,Ze,tt,lt));let ve=.6-O*O-mt*mt-Je*Je-gt*gt;return ve<0?m=0:(ve*=ve,m=ve*ve*this._dot4(r[ie],O,mt,Je,gt)),27*(h+u+d+f+m)}_dot(e,t,n){return e[0]*t+e[1]*n}_dot3(e,t,n,s){return e[0]*t+e[1]*n+e[2]*s}_dot4(e,t,n,s,r){return e[0]*t+e[1]*n+e[2]*s+e[3]*r}}class mi extends ld{constructor(e,t,n=512,s=512,r,a,o){super(),this.width=n,this.height=s,this.clear=!0,this.camera=t,this.scene=e,this.output=0,this._renderGBuffer=!0,this._visibilityCache=[],this.blendIntensity=1,this.pdRings=2,this.pdRadiusExponent=2,this.pdSamples=16,this.gtaoNoiseTexture=zw(),this.pdNoiseTexture=this._generateNoise(),this.gtaoRenderTarget=new yn(this.width,this.height,{type:$t,depthBuffer:!1}),this.pdRenderTarget=this.gtaoRenderTarget.clone(),this.gtaoMaterial=new kt({defines:Object.assign({},Ho.defines),uniforms:Vi.clone(Ho.uniforms),vertexShader:Ho.vertexShader,fragmentShader:Ho.fragmentShader,blending:wn,depthTest:!1,depthWrite:!1}),this.gtaoMaterial.defines.PERSPECTIVE_CAMERA=this.camera.isPerspectiveCamera?1:0,this.gtaoMaterial.uniforms.tNoise.value=this.gtaoNoiseTexture,this.gtaoMaterial.uniforms.resolution.value.set(this.width,this.height),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.normalMaterial=new __,this.normalMaterial.blending=wn,this.pdMaterial=new kt({defines:Object.assign({},Wo.defines),uniforms:Vi.clone(Wo.uniforms),vertexShader:Wo.vertexShader,fragmentShader:Wo.fragmentShader,depthTest:!1,depthWrite:!1}),this.pdMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.pdMaterial.uniforms.tNoise.value=this.pdNoiseTexture,this.pdMaterial.uniforms.resolution.value.set(this.width,this.height),this.pdMaterial.uniforms.lumaPhi.value=10,this.pdMaterial.uniforms.depthPhi.value=2,this.pdMaterial.uniforms.normalPhi.value=3,this.pdMaterial.uniforms.radius.value=8,this.depthRenderMaterial=new kt({defines:Object.assign({},Vo.defines),uniforms:Vi.clone(Vo.uniforms),vertexShader:Vo.vertexShader,fragmentShader:Vo.fragmentShader,blending:wn}),this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this.copyMaterial=new kt({uniforms:Vi.clone(Er.uniforms),vertexShader:Er.vertexShader,fragmentShader:Er.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blendSrc:bh,blendDst:da,blendEquation:xi,blendSrcAlpha:gh,blendDstAlpha:da,blendEquationAlpha:xi}),this.blendMaterial=new kt({uniforms:Vi.clone(qc.uniforms),vertexShader:qc.vertexShader,fragmentShader:qc.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blending:Cm,blendSrc:bh,blendDst:da,blendEquation:xi,blendSrcAlpha:gh,blendDstAlpha:da,blendEquationAlpha:xi}),this._fsQuad=new cd(null),this._originalClearColor=new Be,this.setGBuffer(r?r.depthTexture:void 0,r?r.normalTexture:void 0),a!==void 0&&this.updateGtaoMaterial(a),o!==void 0&&this.updatePdMaterial(o)}setSize(e,t){this.width=e,this.height=t,this.gtaoRenderTarget.setSize(e,t),this.normalRenderTarget&&this.normalRenderTarget.setSize(e,t),this.pdRenderTarget.setSize(e,t),this.gtaoMaterial.uniforms.resolution.value.set(e,t),this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.pdMaterial.uniforms.resolution.value.set(e,t),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse)}dispose(){this.gtaoNoiseTexture.dispose(),this.pdNoiseTexture.dispose(),this.normalRenderTarget&&this.normalRenderTarget.dispose(),this.gtaoRenderTarget.dispose(),this.pdRenderTarget.dispose(),this.normalMaterial.dispose(),this.pdMaterial.dispose(),this.copyMaterial.dispose(),this.depthRenderMaterial.dispose(),this._fsQuad.dispose()}get gtaoMap(){return this.pdRenderTarget.texture}setGBuffer(e,t){if(e!==void 0)this.depthTexture=e,this.normalTexture=t,this._renderGBuffer=!1;else{if(this.normalRenderTarget===void 0){const s=new zs;s.format=Wi,s.type=Os,this.normalRenderTarget=new yn(this.width,this.height,{minFilter:zt,magFilter:zt,type:$t,depthTexture:s})}this.depthTexture=this.normalRenderTarget.depthTexture,this.normalTexture=this.normalRenderTarget.texture,this._renderGBuffer=!0}const n=this.normalTexture?1:0;this.gtaoMaterial.defines.NORMAL_VECTOR_TYPE=n,this.gtaoMaterial.needsUpdate=!0,this.gtaoMaterial.uniforms.tNormal.value=this.normalTexture,this.gtaoMaterial.uniforms.tDepth.value=this.depthTexture,this.pdMaterial.defines.NORMAL_VECTOR_TYPE=n,this.pdMaterial.needsUpdate=!0,this.pdMaterial.uniforms.tNormal.value=this.normalTexture,this.pdMaterial.uniforms.tDepth.value=this.depthTexture,this.depthRenderMaterial.uniforms.tDepth.value=this.depthTexture}setSceneClipBox(e){e?(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX!==1,this.gtaoMaterial.defines.SCENE_CLIP_BOX=1,this.gtaoMaterial.uniforms.sceneBoxMin.value.copy(e.min),this.gtaoMaterial.uniforms.sceneBoxMax.value.copy(e.max)):(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX===0,this.gtaoMaterial.defines.SCENE_CLIP_BOX=0)}updateGtaoMaterial(e){e.radius!==void 0&&(this.gtaoMaterial.uniforms.radius.value=e.radius),e.distanceExponent!==void 0&&(this.gtaoMaterial.uniforms.distanceExponent.value=e.distanceExponent),e.thickness!==void 0&&(this.gtaoMaterial.uniforms.thickness.value=e.thickness),e.distanceFallOff!==void 0&&(this.gtaoMaterial.uniforms.distanceFallOff.value=e.distanceFallOff,this.gtaoMaterial.needsUpdate=!0),e.scale!==void 0&&(this.gtaoMaterial.uniforms.scale.value=e.scale),e.samples!==void 0&&e.samples!==this.gtaoMaterial.defines.SAMPLES&&(this.gtaoMaterial.defines.SAMPLES=e.samples,this.gtaoMaterial.needsUpdate=!0),e.screenSpaceRadius!==void 0&&(e.screenSpaceRadius?1:0)!==this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS&&(this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS=e.screenSpaceRadius?1:0,this.gtaoMaterial.needsUpdate=!0)}updatePdMaterial(e){let t=!1;e.lumaPhi!==void 0&&(this.pdMaterial.uniforms.lumaPhi.value=e.lumaPhi),e.depthPhi!==void 0&&(this.pdMaterial.uniforms.depthPhi.value=e.depthPhi),e.normalPhi!==void 0&&(this.pdMaterial.uniforms.normalPhi.value=e.normalPhi),e.radius!==void 0&&e.radius!==this.radius&&(this.pdMaterial.uniforms.radius.value=e.radius),e.radiusExponent!==void 0&&e.radiusExponent!==this.pdRadiusExponent&&(this.pdRadiusExponent=e.radiusExponent,t=!0),e.rings!==void 0&&e.rings!==this.pdRings&&(this.pdRings=e.rings,t=!0),e.samples!==void 0&&e.samples!==this.pdSamples&&(this.pdSamples=e.samples,t=!0),t&&(this.pdMaterial.defines.SAMPLES=this.pdSamples,this.pdMaterial.defines.SAMPLE_VECTORS=X0(this.pdSamples,this.pdRings,this.pdRadiusExponent),this.pdMaterial.needsUpdate=!0)}render(e,t,n){switch(this._renderGBuffer&&(this._overrideVisibility(),this._renderOverride(e,this.normalMaterial,this.normalRenderTarget,7829503,1),this._restoreVisibility()),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.gtaoMaterial.uniforms.cameraWorldMatrix.value.copy(this.camera.matrixWorld),this._renderPass(e,this.gtaoMaterial,this.gtaoRenderTarget,16777215,1),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this._renderPass(e,this.pdMaterial,this.pdRenderTarget,16777215,1),this.output){case mi.OUTPUT.Off:break;case mi.OUTPUT.Diffuse:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=wn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case mi.OUTPUT.AO:this.copyMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.copyMaterial.blending=wn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case mi.OUTPUT.Denoise:this.copyMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this.copyMaterial.blending=wn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case mi.OUTPUT.Depth:this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this._renderPass(e,this.depthRenderMaterial,this.renderToScreen?null:t);break;case mi.OUTPUT.Normal:this.copyMaterial.uniforms.tDiffuse.value=this.normalTexture||null,this.copyMaterial.blending=wn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case mi.OUTPUT.Default:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=wn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t),this.blendMaterial.uniforms.intensity.value=this.blendIntensity,this.blendMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this._renderPass(e,this.blendMaterial,this.renderToScreen?null:t);break;default:console.warn("THREE.GTAOPass: Unknown output type.")}}_renderPass(e,t,n,s,r){e.getClearColor(this._originalClearColor);const a=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s!=null&&(e.setClearColor(s),e.setClearAlpha(r||0),e.clear()),this._fsQuad.material=t,this._fsQuad.render(e),e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(a)}_renderOverride(e,t,n,s,r){e.getClearColor(this._originalClearColor);const a=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s=t.clearColor||s,r=t.clearAlpha||r,s!=null&&(e.setClearColor(s),e.setClearAlpha(r||0),e.clear()),this.scene.overrideMaterial=t,e.render(this.scene,this.camera),this.scene.overrideMaterial=null,e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(a)}_overrideVisibility(){const e=this.scene,t=this._visibilityCache;e.traverse(function(n){(n.isPoints||n.isLine||n.isLine2)&&n.visible&&(n.visible=!1,t.push(n))})}_restoreVisibility(){const e=this._visibilityCache;for(let t=0;t<e.length;t++)e[t].visible=!0;e.length=0}_generateNoise(e=64){const t=new Vw,n=e*e*4,s=new Uint8Array(n);for(let a=0;a<e;a++)for(let o=0;o<e;o++){const l=a,c=o;s[(a*e+o)*4]=(t.noise(l,c)*.5+.5)*255,s[(a*e+o)*4+1]=(t.noise(l+e,c)*.5+.5)*255,s[(a*e+o)*4+2]=(t.noise(l,c+e)*.5+.5)*255,s[(a*e+o)*4+3]=(t.noise(l+e,c+e)*.5+.5)*255}const r=new Bs(s,e,e,jn,En);return r.wrapS=Zn,r.wrapT=Zn,r.needsUpdate=!0,r}}mi.OUTPUT={Off:-1,Default:0,Diffuse:1,Depth:2,Normal:3,AO:4,Denoise:5};const aa=new D;function Gn(i,e,t,n,s,r){const a=2*Math.PI*s/4,o=Math.max(r-2*s,0),l=Math.PI/4;aa.copy(e),aa[n]=0,aa.normalize();const c=.5*a/(a+o),h=1-aa.angleTo(i)/l;return Math.sign(aa[t])===1?h*c:o/(a+o)+c+c*(1-h)}class $l extends oi{constructor(e=1,t=1,n=1,s=2,r=.1){const a=s*2+1;if(r=Math.min(e/2,t/2,n/2,r),super(1,1,1,a,a,a),this.type="RoundedBoxGeometry",this.parameters={width:e,height:t,depth:n,segments:s,radius:r},a===1)return;const o=this.toNonIndexed();this.index=null,this.attributes.position=o.attributes.position,this.attributes.normal=o.attributes.normal,this.attributes.uv=o.attributes.uv;const l=new D,c=new D,h=new D(e,t,n).divideScalar(2).subScalar(r),u=this.attributes.position.array,d=this.attributes.normal.array,f=this.attributes.uv.array,m=u.length/6,b=new D,g=.5/a;for(let p=0,x=0;p<u.length;p+=3,x+=2)switch(l.fromArray(u,p),c.copy(l),c.x-=Math.sign(c.x)*g,c.y-=Math.sign(c.y)*g,c.z-=Math.sign(c.z)*g,c.normalize(),u[p+0]=h.x*Math.sign(l.x)+c.x*r,u[p+1]=h.y*Math.sign(l.y)+c.y*r,u[p+2]=h.z*Math.sign(l.z)+c.z*r,d[p+0]=c.x,d[p+1]=c.y,d[p+2]=c.z,Math.floor(p/m)){case 0:b.set(1,0,0),f[x+0]=Gn(b,c,"z","y",r,n),f[x+1]=1-Gn(b,c,"y","z",r,t);break;case 1:b.set(-1,0,0),f[x+0]=1-Gn(b,c,"z","y",r,n),f[x+1]=1-Gn(b,c,"y","z",r,t);break;case 2:b.set(0,1,0),f[x+0]=1-Gn(b,c,"x","z",r,e),f[x+1]=Gn(b,c,"z","x",r,n);break;case 3:b.set(0,-1,0),f[x+0]=1-Gn(b,c,"x","z",r,e),f[x+1]=1-Gn(b,c,"z","x",r,n);break;case 4:b.set(0,0,1),f[x+0]=1-Gn(b,c,"x","y",r,e),f[x+1]=1-Gn(b,c,"y","x",r,t);break;case 5:b.set(0,0,-1),f[x+0]=Gn(b,c,"x","y",r,e),f[x+1]=1-Gn(b,c,"y","x",r,t);break}}static fromJSON(e){return new $l(e.width,e.height,e.depth,e.segments,e.radius)}}function Ww(i,e,t,n){const s=new Kn;s.position.copy(i),s.rotation.y=e;const r=new Be("#52789d"),a=new ht(new Qu(31,32,16),new kt({side:mn,depthWrite:!1,toneMapped:!1,uniforms:{horizon:{value:r},zenith:{value:new Be("#081e49")}},vertexShader:`
      varying vec3 ray;
      void main() {
        ray = (modelMatrix * vec4(position, 1.)).xyz - cameraPosition;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.);
      }`,fragmentShader:`
      uniform vec3 horizon, zenith;
      varying vec3 ray;
      void main() {
        float t = smoothstep(-.018, .14, normalize(ray).y);
        gl_FragColor = vec4(mix(horizon,zenith,t),1.);
        #include <colorspace_fragment>
      }`}));s.add(a);const o=document.createElement("canvas");o.width=o.height=128;const l=o.getContext("2d");l.fillStyle="#486485",l.fillRect(0,0,128,128),l.fillStyle="#304966",l.fillRect(0,0,64,64),l.fillRect(64,64,64,64);const c=new fs(o);c.colorSpace=Ot,c.wrapS=c.wrapT=Zn,c.repeat.setScalar(60),c.anisotropy=4;const h=new ht(new Jn(48,48),new dn({map:c,roughness:.9}));h.rotation.x=-Math.PI/2,h.position.y=-.72,h.receiveShadow=!0,s.add(h);const u=new ht(new $l(.84,.036,.56,3,.012),new Sn({color:"#c9d4dd",roughness:.77}));u.position.y=n-.018,u.castShadow=u.receiveShadow=!0,s.add(u);const d=new dn({color:"#526781",roughness:.46,metalness:.34}),f=new Vl(.021,.018,.69,16);for(const p of[-.36,.36])for(const x of[-.22,.22]){const y=new ht(f,d);y.position.set(p,-.375,x),y.castShadow=!0,s.add(y)}const m=document.createElement("canvas");m.width=m.height=256;const b=m.getContext("2d");for(const[p,x,y,v]of[[25,.32,18,-16],[8,.52,2,-2],[2,.82,0,0]])b.filter="blur("+p+"px)",b.fillStyle="rgba(8,17,31,"+x+")",b.beginPath(),b.roundRect(64+y,64+v,128,128,15),b.fill();const g=new ht(new Jn(t*2,t*2),new $n({map:new fs(m),transparent:!0,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-1,polygonOffsetUnits:-1}));return g.rotation.x=-Math.PI/2,g.position.y=n+2e-4,s.add(g),{group:s,fog:new ju(r,2.2,12)}}const qw="#cfc6b8",Xw="#e9e2d6",jw="#ffe0b8",Kw=16,$w=1,lr={sky:qw,wall:Xw,sun:jw,sunlight:Kw,exposure:$w},La=(i,e=.65,t=0)=>new Sn({color:i,roughness:e,metalness:t});function Qa(i,e,t,n,s,r){const a=new ht(e,t);return a.position.set(n,s,r),a.castShadow=a.receiveShadow=!0,i.add(a),a}function cr(i,e,t,n,s,r,a,o,l=0){return Qa(i,l?new $l(t,n,s,2,l):new oi(t,n,s),e,r,a,o)}function Xc(i,e,t,n){const s=document.createElement("canvas");s.width=s.height=128;const r=s.getContext("2d");r.filter="blur(7px)",r.fillStyle="black",r.beginPath(),r.roundRect(21,21,86,86,n?43:7),r.fill();const a=new $n({map:new fs(s),transparent:!0,opacity:.46,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}),o=Qa(i,new Jn(e*1.5,t*1.5),a,0,6e-4,0);o.rotation.x=-Math.PI/2,o.castShadow=o.receiveShadow=!1}function Yw(i,e){function t(c,h,u,d,f,m=0){const b=i.getObjectByName(c+"_prop");return b.position.set(h,u,d),b.scale.setScalar(f),b.rotation.y=m,b}i.traverse(c=>{if(c instanceof ht&&(c.castShadow=c.receiveShadow=!0,c.material.name==="classic_laptop_screen")){const h=c.geometry.getAttribute("position"),u=new Bn().setFromBufferAttribute(h),d=new Rn(new Float32Array(h.count*2),2),f=new D;for(let m=0;m<h.count;m++)u.getParameter(f.fromBufferAttribute(h,m),f),d.setXY(m,f.x,f.y);c.geometry.setAttribute("uv",d),c.material=e}});const n=t("wooden_table_02",0,0,0,1),s=new Bn().setFromObject(n).getSize(new D);n.scale.set(1.56/s.x,.73/s.y,.76/s.z),n.position.y=-.73;const r=t("potted_plant_04",-.68,0,-.12,1.12);Xc(r,.14,.14,!0);const a=t("classic_laptop",-.116,0,-.185,.49,-.25);Xc(a,.65,.44,!1),t("dining_chair_02",.28,-.73,.76,1,3.05),t("hanging_picture_frame_02",-.247,.335,-.377,.405),t("binder_notebook",.12,0,.16,1,-.2),t("book_encyclopedia_set_01",.35,0,-.18,1);const o=t("mug",-.19,0,.13,1,-.2),l=new Kn;l.position.x=-.015,o.add(l),Xc(l,.079,.079,!0),Qa(l,new ja(.037,48),La("#532912",.2),0,.082,0).rotation.x=-Math.PI/2,Qa(l,new Wl(.034,.037,48),La("#b27b47",.45),0,.0822,0).rotation.x=-Math.PI/2}function Ap(i){const e=document.createElement("canvas");e.width=512,e.height=i?512:320;const t=e.getContext("2d"),n=t.createLinearGradient(0,0,0,e.height);if(n.addColorStop(0,i?"#82b7d7":"#69b9c0"),n.addColorStop(.83,i?"#fff8ea":"#ffca91"),t.fillStyle=n,t.fillRect(0,0,512,e.height),i){t.filter="blur(12px)",t.fillStyle="#fffaf1";for(let r=0;r<10;r++)t.beginPath(),t.ellipse(45*r,365+20*Math.sin(r),50,13+7*Math.cos(r),0,0,2*Math.PI),t.fill();t.filter="blur(2px)";for(let r=0;r<10;r++){const a=448+Math.sin(r*8)*30;t.fillStyle=r%2?"#bad0d6":"#d3dfe3",t.fillRect(r*32,a,30,160),t.fillStyle="#fff5d9";for(let o=0;o<20;o++)(o+3*r)%5<2&&t.fillRect(r*32+o%3*8+4,a+Math.floor(o/3)*12+5,4,5)}}else t.fillStyle="#fff3cf",t.beginPath(),t.arc(118,116,42,0,2*Math.PI),t.fill(),["#7c969a","#456974","#1c394c"].forEach((r,a)=>{t.fillStyle=r,t.beginPath(),t.moveTo(0,320);for(let o=0;o<=512;o++)t.lineTo(o,166+47*a+Math.cos(o/77+a*4)*32+Math.sin(o/32)*9);t.lineTo(512,320),t.fill()});const s=new fs(e);return s.colorSpace=Ot,s}function Jw(){const i=document.createElement("canvas");i.width=i.height=256;const e=i.getContext("2d");e.filter="blur(5px)",e.fillStyle="white";for(let t=0;t<2;t++)for(let n=0;n<3;n++)e.fillRect(t*128+4,n*85+4,120,77);return new fs(i)}class Zw extends mi{needsDepthTexture=!0;setDepthTexture(e){this.setGBuffer(e)}setSize(e,t){super.setSize(Math.ceil(e/2),Math.ceil(t/2))}}class Qw{morningFrame={height:.308,width:.365,offset:.26,centerY:.155};liveFrame={height:.285,width:.245,offset:0,centerY:.166,front:!0};get framing(){return this.asked==="live"?this.liveFrame:this.morningFrame}hdr;furnished;roomReady=new Promise(e=>{this.furnished=e});scenery=new Kn;studio;mount;build;builtAt=0;request=0;afterRoomDraw;asked="";shown="";environments=new Map;get room(){return this.shown}live=!1;windows=Jw();loadingPerson;person;personTime=0;async placePerson(e="type"){if(!await this.roomReady||this.disposed)throw Error("Morning room unavailable");const{morningPerson:t}=await ur(async()=>{const{morningPerson:n}=await import("./person.js?v=cd0d6b32a6b6");return{morningPerson:n}},[],import.meta.url);this.loadingPerson??=t(this.scenery,this.renderer,e,()=>this.disposed);try{return this.person=await this.loadingPerson}catch(n){throw this.loadingPerson=void 0,n}}scene;pickCamera;onHead(e,t,n){const s=this.scene.getObjectByName(n);if(!s)return!1;const r=new ad;return r.setFromCamera(new re(e,t),this.pickCamera),r.intersectObject(s,!0).length>0}renderer;ao;air;bloom;motes=ew();plume=tw();drift=!0;afterDraw;lightStarted=performance.now();lastFrame=performance.now();head;headBone="";eye=new D;motion=matchMedia("(prefers-reduced-motion: reduce)");lighting;disposed=!1;key=new id("#ffdcb0",3.2,0,.2,.25,0);wall=La("#ffffff",.94);floor=La("#a98a68",.7);desk;sky=new $n({map:Ap(!0)});display=new Sn({color:"#141925",roughness:.2,emissive:16777215,emissiveMap:Ap(!1)});loader=new V0().setMeshoptDecoder(nw);level;fixed;budget=new kw;constructor(e){const t=e.getContext("webgl2",{antialias:!0,alpha:!1,powerPreference:"high-performance"}),n=t?.getExtension("WEBGL_debug_renderer_info"),s=n&&/swiftshader|llvmpipe|software rasterizer/i.test(t.getParameter(n.UNMASKED_RENDERER_WEBGL)),r=new URLSearchParams(location.search).get("quality");this.fixed=r==="low"||r==="medium"||r==="high",this.hdr=!!t?.getExtension("EXT_color_buffer_float")&&r!=="low"&&(!s||this.fixed),this.level=this.hdr?r==="medium"?"medium":"high":"low"}get pixelRatio(){return this.level==="high"?2:this.level==="medium"?1.25:1}furnish(e,t,n,s,r){this.scene=e,this.pickCamera=n,this.renderer=t;const a=()=>{this.drift=!1};t.domElement.addEventListener("pointerdown",a,{once:!0}),t.domElement.addEventListener("wheel",a,{once:!0,passive:!0}),this.sky.map.wrapS=ka,this.desk=new Sn({map:s,roughness:.55}),e.add(this.scenery),this.mount=r;const o=cr(this.scenery,this.desk,1.56,.034,.76,0,-.017,0,.006);requestAnimationFrame(()=>requestAnimationFrame(()=>{this.disposed||(this.loader.load("room.glb",({scene:d})=>{this.disposed||(Yw(d,this.display),this.scenery.add(d,this.plume),this.furnished(!0),o.visible=!1,t.domElement.dataset.room="ready",Xg())},void 0,d=>{this.furnished(!1),t.domElement.dataset.room="fallback",console.warn("Could not load the desk",d)}),new Ep().load("daylight.hdr",d=>{if(this.disposed){d.dispose();return}d.mapping=Ta,this.lighting=d,this.build||this.daylight(),e.remove(u),t.domElement.dataset.environment="daylight"},void 0,()=>{t.domElement.dataset.environment="fallback"}))})),cr(this.scenery,this.floor,12,.04,10,0,-.75,0);const l=La("#ede8de");cr(this.scenery,this.wall,14,6,.04,0,1,-.41).castShadow=!1;const c=-1.21,h=1.32;Qa(this.scenery,new Jn(h,1.45),this.sky,c,.89,-.38).castShadow=!1;for(const d of[-h/2,0,h/2])cr(this.scenery,l,.038,1.48,.055,c+d,.89,-.36);for(const d of[.16,.65,1.14,1.61])cr(this.scenery,l,h+.05,.036,.07,c,d,-.36);cr(this.scenery,l,h+.1,.034,.135,c,.14,-.32,.005),e.fog=null;const u=new A0(16775405,12886147,1.35);if(e.add(u),Object.assign(this.key.shadow.camera,{near:2,far:10}),Object.assign(this.key.shadow,{bias:-4e-4,normalBias:.02,radius:3}),e.add(this.key,this.key.target),this.scenery.add(this.motes),this.hdr){this.air=new QM(n),this.bloom=new Ur(new re(1,1),.04,.6,1.5);const d=this.ao=new Zw(e,n,1,1);d.blendIntensity=1,d.updateGtaoMaterial({radius:.08,distanceExponent:1,thickness:1,distanceFallOff:1,scale:1,samples:16}),d.updatePdMaterial({lumaPhi:10,depthPhi:2,normalPhi:3,radius:4,radiusExponent:1,rings:2,samples:16})}this.quality(this.level),this.select(Xi)}quality(e){this.level=e,this.renderer.domElement.dataset.quality=e,this.renderer.shadowMap.enabled=e!=="low",this.key.castShadow=e!=="low",this.key.shadow.map?.dispose(),this.key.shadow.map=null,this.key.shadow.mapSize.setScalar(e==="high"?2048:1024),this.motes.geometry.setDrawRange(0,e==="high"?250:e==="medium"?80:60),this.ao&&this.air&&this.bloom&&(this.bloom.enabled=e==="high",this.renderer.setEffects(e==="low"?[]:[this.ao,this.air,this.bloom])),this.build?.quality?.(e)}daylight(){this.lighting&&(this.scene.environment=this.lighting,this.scene.environmentIntensity=this.hdr?.58:.86,this.scene.environmentRotation.y=2.9)}environment(e){let t=this.environments.get(e);return t||(t=hm(e).then(async n=>{const s=URL.createObjectURL(new Blob([n]));try{return await new Ep().loadAsync(s)}finally{URL.revokeObjectURL(s)}}).then(n=>(n.mapping=Ta,n)),this.environments.set(e,t),t.catch(()=>this.environments.delete(e))),t}leave(){this.build&&(this.build.root.removeFromParent(),this.build.dispose(),this.build=void 0)}select(e){const t=xr(e);if(!t&&e!=="live"||e===this.asked||!this.scene)return;this.asked=e;const n=++this.request;if(this.afterRoomDraw=void 0,t?.load){const s=jg(t),r=this.renderer.domElement;r.dataset.loading=e;const a=()=>!this.disposed&&this.request===n;yu(t,o=>{a()&&s(o)}).then(o=>a()&&o?o.build({scene:this.scene,renderer:this.renderer,camera:this.pickCamera,loader:this.loader,hdr:this.hdr,quality:this.level}):void 0).then(async o=>{if(!o)return;a()&&s(80);const l=o.environment&&await this.environment(o.environment.url).catch(()=>{});if(!a()){o.dispose();return}this.leave(),this.live=!1,this.scenery.visible=!1,this.studio&&(this.studio.group.visible=!1),this.scene.fog=null,this.air&&(this.air.enabled=!1),this.bloom&&(this.bloom.strength=.04),this.build=o,this.builtAt=performance.now(),this.scene.add(o.root),this.furnishRoom(o,l),o.quality?.(this.level),this.shown=r.dataset.place=e,this.afterRoomDraw=()=>{s(100),sc()}}).catch(o=>{console.warn(`Could not load the room ${e}`,o),a()&&(this.asked=this.shown,window.dispatchEvent(new CustomEvent("mirror:room-error",{detail:this.shown})),sc(!0))}).finally(()=>{a()&&delete r.dataset.loading});return}if(sc(),delete this.renderer.domElement.dataset.loading,this.leave(),this.shown=e,this.daylight(),this.key.visible=!0,this.live=e==="live",this.scenery.visible=!this.live,this.live&&!this.studio){const{base:s,forward:r,width:a,foot:o}=this.mount;this.studio=Ww(s,r,a,o),this.scene.add(this.studio.group)}this.studio&&(this.studio.group.visible=this.live),this.scene.fog=this.live&&this.studio?this.studio.fog:null,this.air&&(this.air.enabled=!this.live),this.bloom&&(this.bloom.strength=this.live?.18:.04),this.key.map=this.live?null:this.windows,this.renderer.domElement.dataset.place=e,this.scene.background=new Be(lr.sky),this.renderer.toneMapping=this.hdr?_l:Ua,this.renderer.toneMappingExposure=lr.exposure,this.sky.color.fromArray([1.18,1.52,1.9]),this.wall.color.set(lr.wall),this.desk.color.set("#b98d63"),this.key.color.set(lr.sun),this.key.intensity=lr.sunlight,this.key.position.set(-2.3,2.3,-2.9),this.key.target.position.set(-.85,0,0),this.key.angle=.14,this.key.penumbra=.2,this.live&&(this.scene.background=new Be("#c4d0d8"),this.key.color.set("#fff5e8"),this.key.position.set(1.1,2.9,2.3),this.key.target.position.copy(this.mount.base),this.key.angle=.42,this.key.penumbra=.9),this.display.emissiveIntensity=this.hdr?2.2:.96}furnishRoom(e,t){this.scene.background=new Be(e.sky??"#20242a"),this.renderer.toneMapping=this.hdr?_l:Ua,this.renderer.toneMappingExposure=e.exposure??1,t?(this.scene.environment=t,this.scene.environmentIntensity=(e.environment?.intensity??.6)*(this.hdr?1:1.4),this.scene.environmentRotation.y=e.environment?.rotation??0):this.daylight();const n=e.sun;this.key.visible=!!n,n&&(this.key.color.set(n.color),this.key.intensity=n.intensity*(this.hdr?1:.31),this.key.position.set(...n.position),this.key.target.position.set(...n.target),this.key.angle=n.angle,this.key.penumbra=n.penumbra??.3,this.key.map=n.panes?this.windows:null)}render(e,t,n,s=0){const r=performance.now();!this.live&&!this.build&&this.person?.update((r-this.personTime)/1e3),this.personTime=r,this.headBone&&(this.head??=t.getObjectByName(this.headBone));const a=this.motion.matches?0:(r-this.lightStarted)/1e3;if(this.build)this.build.update?.(this.motion.matches?0:(r-this.builtAt)/1e3,Math.min(.1,(r-this.lastFrame)/1e3)),this.air?.focus(n,this.level==="high",this.head,0);else{const l=a%56,h=1-.3*(Wa.smoothstep(l,30,36)-Wa.smoothstep(l,43,49));this.key.intensity=this.live?2.1:(this.hdr?lr.sunlight:5)*h,this.air?.focus(n,this.level==="high",this.head,this.live?0:h)}if(this.lastFrame=r,this.plume.material.uniforms.seconds.value=a,this.motes.material.uniforms.seconds.value=a,this.sky.map.offset.x=.11*Math.sin(.026*a),this.eye.copy(n.position),!this.live&&this.drift&&a&&n.translateX(.014*Math.sin(.19*a)),e.render(t,n),this.afterRoomDraw?.(),this.afterRoomDraw=void 0,this.afterDraw?.(e.domElement),n.position.copy(this.eye),n.updateMatrixWorld(),!this.hdr||this.fixed)return;const o=this.budget.sample(r,performance.now()-r,this.level,s);this.level!==o&&this.quality(o)}dispose(){this.leave(),this.key.shadow.dispose(),this.windows.dispose(),this.furnished(!1),this.disposed=!0,this.lighting?.dispose();for(const e of this.environments.values())e.then(t=>t.dispose(),()=>{});this.ao?.gtaoMaterial.dispose(),this.ao?.blendMaterial.dispose(),this.ao?.dispose(),this.air?.dispose(),this.bloom?.dispose()}}const Rp={type:"change"},hd={type:"start"},j0={type:"end"},qo=new Br,Cp=new Gi,e3=Math.cos(70*Wa.DEG2RAD),Xt=new D,Mn=2*Math.PI,St={NONE:-1,ROTATE:0,DOLLY:1,PAN:2,TOUCH_ROTATE:3,TOUCH_PAN:4,TOUCH_DOLLY_PAN:5,TOUCH_DOLLY_ROTATE:6},jc=1e-6;class t3 extends ex{constructor(e,t=null){super(e,t),this.state=St.NONE,this.target=new D,this.cursor=new D,this.minDistance=0,this.maxDistance=1/0,this.minZoom=0,this.maxZoom=1/0,this.minTargetRadius=0,this.maxTargetRadius=1/0,this.minPolarAngle=0,this.maxPolarAngle=Math.PI,this.minAzimuthAngle=-1/0,this.maxAzimuthAngle=1/0,this.enableDamping=!1,this.dampingFactor=.05,this.enableZoom=!0,this.zoomSpeed=1,this.enableRotate=!0,this.rotateSpeed=1,this.keyRotateSpeed=1,this.enablePan=!0,this.panSpeed=1,this.screenSpacePanning=!0,this.keyPanSpeed=7,this.zoomToCursor=!1,this.autoRotate=!1,this.autoRotateSpeed=2,this.keys={LEFT:"ArrowLeft",UP:"ArrowUp",RIGHT:"ArrowRight",BOTTOM:"ArrowDown"},this.mouseButtons={LEFT:Sr.ROTATE,MIDDLE:Sr.DOLLY,RIGHT:Sr.PAN},this.touches={ONE:br.ROTATE,TWO:br.DOLLY_PAN},this.target0=this.target.clone(),this.position0=this.object.position.clone(),this.zoom0=this.object.zoom,this._cursorStyle="auto",this._domElementKeyEvents=null,this._lastPosition=new D,this._lastQuaternion=new Qn,this._lastTargetPosition=new D,this._quat=new Qn().setFromUnitVectors(e.up,new D(0,1,0)),this._quatInverse=this._quat.clone().invert(),this._spherical=new Jf,this._sphericalDelta=new Jf,this._scale=1,this._panOffset=new D,this._rotateStart=new re,this._rotateEnd=new re,this._rotateDelta=new re,this._panStart=new re,this._panEnd=new re,this._panDelta=new re,this._dollyStart=new re,this._dollyEnd=new re,this._dollyDelta=new re,this._dollyDirection=new D,this._mouse=new re,this._performCursorZoom=!1,this._pointers=[],this._pointerPositions={},this._controlActive=!1,this._onPointerMove=i3.bind(this),this._onPointerDown=n3.bind(this),this._onPointerUp=s3.bind(this),this._onContextMenu=u3.bind(this),this._onMouseWheel=o3.bind(this),this._onKeyDown=l3.bind(this),this._onTouchStart=c3.bind(this),this._onTouchMove=h3.bind(this),this._onMouseDown=r3.bind(this),this._onMouseMove=a3.bind(this),this._interceptControlDown=d3.bind(this),this._interceptControlUp=f3.bind(this),this.domElement!==null&&this.connect(this.domElement),this.update()}set cursorStyle(e){this._cursorStyle=e,e==="grab"?this.domElement.style.cursor="grab":this.domElement.style.cursor="auto"}get cursorStyle(){return this._cursorStyle}connect(e){super.connect(e),this.domElement.addEventListener("pointerdown",this._onPointerDown),this.domElement.addEventListener("pointercancel",this._onPointerUp),this.domElement.addEventListener("contextmenu",this._onContextMenu),this.domElement.addEventListener("wheel",this._onMouseWheel,{passive:!1}),this.domElement.ownerDocument.addEventListener("keydown",this._interceptControlDown,{passive:!0,capture:!0}),this.domElement.style.touchAction="none"}disconnect(){this.state=St.NONE,this.domElement.removeEventListener("pointerdown",this._onPointerDown),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.domElement.removeEventListener("pointercancel",this._onPointerUp),this.domElement.removeEventListener("wheel",this._onMouseWheel),this.domElement.removeEventListener("contextmenu",this._onContextMenu),this.stopListenToKeyEvents(),this.domElement.ownerDocument.removeEventListener("keydown",this._interceptControlDown,{capture:!0}),this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{capture:!0}),this._controlActive=!1,this._pointers.length=0,this._pointerPositions={},this.domElement.style.touchAction="",this.domElement.style.cursor="auto"}dispose(){this.disconnect()}getPolarAngle(){return this._spherical.phi}getAzimuthalAngle(){return this._spherical.theta}getDistance(){return this.object.position.distanceTo(this.target)}listenToKeyEvents(e){e.addEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=e}stopListenToKeyEvents(){this._domElementKeyEvents!==null&&(this._domElementKeyEvents.removeEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=null)}saveState(){this.target0.copy(this.target),this.position0.copy(this.object.position),this.zoom0=this.object.zoom}reset(){this.target.copy(this.target0),this.object.position.copy(this.position0),this.object.zoom=this.zoom0,this.object.updateProjectionMatrix(),this.dispatchEvent(Rp),this.update(),this.state=St.NONE}pan(e,t){this._pan(e,t),this.update()}dollyIn(e){this._dollyIn(e),this.update()}dollyOut(e){this._dollyOut(e),this.update()}rotateLeft(e){this._rotateLeft(e),this.update()}rotateUp(e){this._rotateUp(e),this.update()}update(e=null){const t=this.object.position;Xt.copy(t).sub(this.target),Xt.applyQuaternion(this._quat),this._spherical.setFromVector3(Xt),this.autoRotate&&this.state===St.NONE&&this._rotateLeft(this._getAutoRotationAngle(e)),this.enableDamping?(this._spherical.theta+=this._sphericalDelta.theta*this.dampingFactor,this._spherical.phi+=this._sphericalDelta.phi*this.dampingFactor):(this._spherical.theta+=this._sphericalDelta.theta,this._spherical.phi+=this._sphericalDelta.phi);let n=this.minAzimuthAngle,s=this.maxAzimuthAngle;isFinite(n)&&isFinite(s)&&(n<-Math.PI?n+=Mn:n>Math.PI&&(n-=Mn),s<-Math.PI?s+=Mn:s>Math.PI&&(s-=Mn),n<=s?this._spherical.theta=Math.max(n,Math.min(s,this._spherical.theta)):this._spherical.theta=this._spherical.theta>(n+s)/2?Math.max(n,this._spherical.theta):Math.min(s,this._spherical.theta)),this._spherical.phi=Math.max(this.minPolarAngle,Math.min(this.maxPolarAngle,this._spherical.phi)),this._spherical.makeSafe(),this.enableDamping===!0?this.target.addScaledVector(this._panOffset,this.dampingFactor):this.target.add(this._panOffset),this.target.sub(this.cursor),this.target.clampLength(this.minTargetRadius,this.maxTargetRadius),this.target.add(this.cursor);let r=!1;if(this.zoomToCursor&&this._performCursorZoom||this.object.isOrthographicCamera)this._spherical.radius=this._clampDistance(this._spherical.radius);else{const a=this._spherical.radius;this._spherical.radius=this._clampDistance(this._spherical.radius*this._scale),r=a!=this._spherical.radius}if(Xt.setFromSpherical(this._spherical),Xt.applyQuaternion(this._quatInverse),t.copy(this.target).add(Xt),this.object.lookAt(this.target),this.enableDamping===!0?(this._sphericalDelta.theta*=1-this.dampingFactor,this._sphericalDelta.phi*=1-this.dampingFactor,this._panOffset.multiplyScalar(1-this.dampingFactor)):(this._sphericalDelta.set(0,0,0),this._panOffset.set(0,0,0)),this.zoomToCursor&&this._performCursorZoom){let a=null;if(this.object.isPerspectiveCamera){const o=Xt.length();a=this._clampDistance(o*this._scale);const l=o-a;this.object.position.addScaledVector(this._dollyDirection,l),this.object.updateMatrixWorld(),r=!!l}else if(this.object.isOrthographicCamera){const o=new D(this._mouse.x,this._mouse.y,0);o.unproject(this.object);const l=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),this.object.updateProjectionMatrix(),r=l!==this.object.zoom;const c=new D(this._mouse.x,this._mouse.y,0);c.unproject(this.object),this.object.position.sub(c).add(o),this.object.updateMatrixWorld(),a=Xt.length()}else console.warn("WARNING: OrbitControls.js encountered an unknown camera type - zoom to cursor disabled."),this.zoomToCursor=!1;a!==null&&(this.screenSpacePanning?this.target.set(0,0,-1).transformDirection(this.object.matrix).multiplyScalar(a).add(this.object.position):(qo.origin.copy(this.object.position),qo.direction.set(0,0,-1).transformDirection(this.object.matrix),Math.abs(this.object.up.dot(qo.direction))<e3?this.object.lookAt(this.target):(Cp.setFromNormalAndCoplanarPoint(this.object.up,this.target),qo.intersectPlane(Cp,this.target))))}else if(this.object.isOrthographicCamera){const a=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),a!==this.object.zoom&&(this.object.updateProjectionMatrix(),r=!0)}return this._scale=1,this._performCursorZoom=!1,r||this._lastPosition.distanceToSquared(this.object.position)>jc||8*(1-this._lastQuaternion.dot(this.object.quaternion))>jc||this._lastTargetPosition.distanceToSquared(this.target)>jc?(this.dispatchEvent(Rp),this._lastPosition.copy(this.object.position),this._lastQuaternion.copy(this.object.quaternion),this._lastTargetPosition.copy(this.target),!0):!1}_getAutoRotationAngle(e){return e!==null?Mn/60*this.autoRotateSpeed*e:Mn/60/60*this.autoRotateSpeed}_getZoomScale(e){const t=Math.abs(e*.01);return Math.pow(.95,this.zoomSpeed*t)}_rotateLeft(e){this._sphericalDelta.theta-=e}_rotateUp(e){this._sphericalDelta.phi-=e}_panLeft(e,t){Xt.setFromMatrixColumn(t,0),Xt.multiplyScalar(-e),this._panOffset.add(Xt)}_panUp(e,t){this.screenSpacePanning===!0?Xt.setFromMatrixColumn(t,1):(Xt.setFromMatrixColumn(t,0),Xt.crossVectors(this.object.up,Xt)),Xt.multiplyScalar(e),this._panOffset.add(Xt)}_pan(e,t){const n=this.domElement;if(this.object.isPerspectiveCamera){const s=this.object.position;Xt.copy(s).sub(this.target);let r=Xt.length();r*=Math.tan(this.object.fov/2*Math.PI/180),this._panLeft(2*e*r/n.clientHeight,this.object.matrix),this._panUp(2*t*r/n.clientHeight,this.object.matrix)}else this.object.isOrthographicCamera?(this._panLeft(e*(this.object.right-this.object.left)/this.object.zoom/n.clientWidth,this.object.matrix),this._panUp(t*(this.object.top-this.object.bottom)/this.object.zoom/n.clientHeight,this.object.matrix)):(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - pan disabled."),this.enablePan=!1)}_dollyOut(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale/=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_dollyIn(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale*=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_updateZoomParameters(e,t){if(!this.zoomToCursor)return;this._performCursorZoom=!0;const n=this.domElement.getBoundingClientRect(),s=e-n.left,r=t-n.top,a=n.width,o=n.height;this._mouse.x=s/a*2-1,this._mouse.y=-(r/o)*2+1,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()}_clampDistance(e){return Math.max(this.minDistance,Math.min(this.maxDistance,e))}_handleMouseDownRotate(e){this._rotateStart.set(e.clientX,e.clientY)}_handleMouseDownDolly(e){this._updateZoomParameters(e.clientX,e.clientY),this._dollyStart.set(e.clientX,e.clientY)}_handleMouseDownPan(e){this._panStart.set(e.clientX,e.clientY)}_handleMouseMoveRotate(e){this._rotateEnd.set(e.clientX,e.clientY),this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(Mn*this._rotateDelta.x/t.clientHeight),this._rotateUp(Mn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd),this.update()}_handleMouseMoveDolly(e){this._dollyEnd.set(e.clientX,e.clientY),this._dollyDelta.subVectors(this._dollyEnd,this._dollyStart),this._dollyDelta.y>0?this._dollyOut(this._getZoomScale(this._dollyDelta.y)):this._dollyDelta.y<0&&this._dollyIn(this._getZoomScale(this._dollyDelta.y)),this._dollyStart.copy(this._dollyEnd),this.zoomToCursor&&(this._performCursorZoom=!0,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()),this.update()}_handleMouseMovePan(e){this._panEnd.set(e.clientX,e.clientY),this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd),this.update()}_handleMouseWheel(e){this._updateZoomParameters(e.clientX,e.clientY),e.deltaY<0?this._dollyIn(this._getZoomScale(e.deltaY)):e.deltaY>0&&this._dollyOut(this._getZoomScale(e.deltaY)),this.update()}_handleKeyDown(e){let t=!1;switch(e.code){case this.keys.UP:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(Mn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,this.keyPanSpeed),t=!0;break;case this.keys.BOTTOM:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(-Mn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,-this.keyPanSpeed),t=!0;break;case this.keys.LEFT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(Mn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(this.keyPanSpeed,0),t=!0;break;case this.keys.RIGHT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(-Mn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(-this.keyPanSpeed,0),t=!0;break}t&&(e.preventDefault(),this.update())}_handleTouchStartRotate(e){if(this._pointers.length===1)this._rotateStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._rotateStart.set(n,s)}}_handleTouchStartPan(e){if(this._pointers.length===1)this._panStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panStart.set(n,s)}}_handleTouchStartDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,r=Math.sqrt(n*n+s*s);this._dollyStart.set(0,r)}_handleTouchStartDollyPan(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enablePan&&this._handleTouchStartPan(e)}_handleTouchStartDollyRotate(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enableRotate&&this._handleTouchStartRotate(e)}_handleTouchMoveRotate(e){if(this._pointers.length==1)this._rotateEnd.set(e.pageX,e.pageY);else{const n=this._getSecondPointerPosition(e),s=.5*(e.pageX+n.x),r=.5*(e.pageY+n.y);this._rotateEnd.set(s,r)}this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(Mn*this._rotateDelta.x/t.clientHeight),this._rotateUp(Mn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd)}_handleTouchMovePan(e){if(this._pointers.length===1)this._panEnd.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panEnd.set(n,s)}this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd)}_handleTouchMoveDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,r=Math.sqrt(n*n+s*s);this._dollyEnd.set(0,r),this._dollyDelta.set(0,Math.pow(this._dollyEnd.y/this._dollyStart.y,this.zoomSpeed)),this._dollyOut(this._dollyDelta.y),this._dollyStart.copy(this._dollyEnd);const a=(e.pageX+t.x)*.5,o=(e.pageY+t.y)*.5;this._updateZoomParameters(a,o)}_handleTouchMoveDollyPan(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enablePan&&this._handleTouchMovePan(e)}_handleTouchMoveDollyRotate(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enableRotate&&this._handleTouchMoveRotate(e)}_addPointer(e){this._pointers.push(e.pointerId)}_removePointer(e){delete this._pointerPositions[e.pointerId];for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId){this._pointers.splice(t,1);return}}_isTrackingPointer(e){for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId)return!0;return!1}_trackPointer(e){let t=this._pointerPositions[e.pointerId];t===void 0&&(t=new re,this._pointerPositions[e.pointerId]=t),t.set(e.pageX,e.pageY)}_getSecondPointerPosition(e){const t=e.pointerId===this._pointers[0]?this._pointers[1]:this._pointers[0];return this._pointerPositions[t]}_customWheelEvent(e){const t=e.deltaMode,n={clientX:e.clientX,clientY:e.clientY,deltaY:e.deltaY};switch(t){case 1:n.deltaY*=16;break;case 2:n.deltaY*=100;break}return e.ctrlKey&&!this._controlActive&&(n.deltaY*=10),n}}function n3(i){this.enabled!==!1&&(this._pointers.length===0&&(this.domElement.setPointerCapture(i.pointerId),this.domElement.ownerDocument.addEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.addEventListener("pointerup",this._onPointerUp)),!this._isTrackingPointer(i)&&(this._addPointer(i),i.pointerType==="touch"?this._onTouchStart(i):this._onMouseDown(i),this._cursorStyle==="grab"&&(this.domElement.style.cursor="grabbing")))}function i3(i){this.enabled!==!1&&(i.pointerType==="touch"?this._onTouchMove(i):this._onMouseMove(i))}function s3(i){switch(this._removePointer(i),this._pointers.length){case 0:this.domElement.releasePointerCapture(i.pointerId),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.dispatchEvent(j0),this.state=St.NONE,this._cursorStyle==="grab"&&(this.domElement.style.cursor="grab");break;case 1:const e=this._pointers[0],t=this._pointerPositions[e];this._onTouchStart({pointerId:e,pageX:t.x,pageY:t.y});break}}function r3(i){let e;switch(i.button){case 0:e=this.mouseButtons.LEFT;break;case 1:e=this.mouseButtons.MIDDLE;break;case 2:e=this.mouseButtons.RIGHT;break;default:e=-1}switch(e){case Sr.DOLLY:if(this.enableZoom===!1)return;this._handleMouseDownDolly(i),this.state=St.DOLLY;break;case Sr.ROTATE:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=St.PAN}else{if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=St.ROTATE}break;case Sr.PAN:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=St.ROTATE}else{if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=St.PAN}break;default:this.state=St.NONE}this.state!==St.NONE&&this.dispatchEvent(hd)}function a3(i){switch(this.state){case St.ROTATE:if(this.enableRotate===!1)return;this._handleMouseMoveRotate(i);break;case St.DOLLY:if(this.enableZoom===!1)return;this._handleMouseMoveDolly(i);break;case St.PAN:if(this.enablePan===!1)return;this._handleMouseMovePan(i);break}}function o3(i){this.enabled===!1||this.enableZoom===!1||this.state!==St.NONE||(i.preventDefault(),this.dispatchEvent(hd),this._handleMouseWheel(this._customWheelEvent(i)),this.dispatchEvent(j0))}function l3(i){this.enabled!==!1&&this._handleKeyDown(i)}function c3(i){switch(this._trackPointer(i),this._pointers.length){case 1:switch(this.touches.ONE){case br.ROTATE:if(this.enableRotate===!1){this.state=St.NONE;break}this._handleTouchStartRotate(i),this.state=St.TOUCH_ROTATE;break;case br.PAN:if(this.enablePan===!1){this.state=St.NONE;break}this._handleTouchStartPan(i),this.state=St.TOUCH_PAN;break;default:this.state=St.NONE}break;case 2:switch(this.touches.TWO){case br.DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchStartDollyPan(i),this.state=St.TOUCH_DOLLY_PAN;break;case br.DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchStartDollyRotate(i),this.state=St.TOUCH_DOLLY_ROTATE;break;default:this.state=St.NONE}break;default:this.state=St.NONE}this.state!==St.NONE&&this.dispatchEvent(hd)}function h3(i){switch(this._trackPointer(i),this.state){case St.TOUCH_ROTATE:if(this.enableRotate===!1)return;this._handleTouchMoveRotate(i),this.update();break;case St.TOUCH_PAN:if(this.enablePan===!1)return;this._handleTouchMovePan(i),this.update();break;case St.TOUCH_DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchMoveDollyPan(i),this.update();break;case St.TOUCH_DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchMoveDollyRotate(i),this.update();break;default:this.state=St.NONE}}function u3(i){this.enabled!==!1&&i.preventDefault()}function d3(i){i.key==="Control"&&(this._controlActive=!0,this.domElement.ownerDocument.addEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}function f3(i){i.key==="Control"&&(this._controlActive=!1,this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}const Ds=["pitch","roll","yaw","shoulder","elbow"],Bi=[0,0,0,0,0],du=360/4096,K0=[-1,1,1,1,1],$0=i=>i.map((e,t)=>e===0?0:e*K0[t]*du),p3={low:[398,1032,1075,884,850],high:[1016,998,1127,378,378]},Pp=i=>Math.floor(i*10)/10;function m3(i){const e={};return Ds.forEach((t,n)=>{const s=Pp(i.low[n]*du),r=Pp(i.high[n]*du);e[t]=K0[n]>0?[-s,r]:[-r,s]}),e}m3(p3);const Y0=[1900,2044,2015,2639,2570],nn=32,fu={t:0,color:"#ffd9a8",effect:"solid",speed:1},g3=i=>{const e=/^#?([0-9a-f]{6})$/i.exec(i.trim());if(!e)return[1,.85,.66];const t=parseInt(e[1],16);return[(t>>16&255)/255,(t>>8&255)/255,(t&255)/255]},b3=(i,e,t)=>{const n=Math.floor(i*6),s=i*6-n,r=t*(1-e),a=t*(1-s*e),o=t*(1-(1-s)*e);return[[t,o,r],[a,t,r],[r,t,o],[r,a,t],[o,r,t],[t,r,a]][(n%6+6)%6]},Kc=(i,e)=>{const t=Math.sin(i*127.1+e*311.7)*43758.5453;return t-Math.floor(t)},v3=(i,e)=>{const t=Math.floor(e),n=e-t,s=n*n*(3-2*n);return Kc(i,t)+(Kc(i,t+1)-Kc(i,t))*s};function Pl(i,e,t){const[n,s,r]=g3(i.color),a=Math.max(.05,i.speed||1),o=Math.max(0,e);for(let l=0;l<nn;l+=1){let c=1,h=n,u=s,d=r;switch(i.effect){case"off":c=0;break;case"solid":break;case"breathing":c=Math.sin(Math.PI*(o/(3/a)%1));break;case"candle":c=.8+.2*v3(l,o*(1.2+2*a));break;case"blink":c=Math.floor(o*a*6)%2===0?1:0;break;case"flash":{const f=.15/a,m=f+.1/a;c=o>=3*m||o%m<f?1:0;break}case"pulse":{const f=o/(.04/a)%nn,m=Math.max(2,nn/6),b=Math.abs(l-f),g=Math.min(b,nn-b);c=Math.max(0,1-g/m);break}case"rainbow":[h,u,d]=b3((o*a/3+l/nn)%1,1,1);break}t[l*3]=h*c,t[l*3+1]=u*c,t[l*3+2]=d*c}}function _3(i,e,t,n){let s=0;for(let o=0;o<i.length;o+=1)i[o].t<=e&&(s=o);const r=i[s]||fu;Pl(r,e-r.t,t);const a=(e-r.t)/.25;if(s>0&&a<1){const o=i[s-1];Pl(o,e-o.t,n);for(let l=0;l<t.length;l+=1)t[l]=n[l]+(t[l]-n[l])*a}}const x3={step_ms:52,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-6,0,0,5,13],[-13,0,0,11,27],[-21,0,0,19,43],[-36,0,0,37,75],[-40,0,0,42,83],[-42,0,0,45,87],[-44,0,0,47,90],[-45,0,0,49,91],[-45,0,0,49,92],[-45,0,0,50,92],[-45,0,0,51,92],[-45,0,0,51,92],[-45,0,0,50,92],[-36,0,0,37,75],[-27,0,0,25,56],[-15,0,0,10,34],[-3,0,0,-4,9],[10,0,0,-18,-17],[22,0,0,-30,-42],[33,0,0,-39,-66],[50,0,0,-51,-103],[55,0,0,-55,-114],[58,0,0,-60,-119],[61,0,0,-71,-120],[62,0,0,-77,-120],[63,0,0,-82,-120],[65,0,0,-90,-120],[65,0,0,-91,-120],[65,0,0,-92,-120],[65,0,0,-93,-120],[55,0,0,-81,-101],[45,0,0,-67,-82],[33,0,0,-50,-61],[10,0,0,-16,-19],[3,0,0,-5,-5],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},y3={step_ms:51,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-2,0,0],[0,0,-11,-1,0],[0,0,-21,-2,0],[0,1,-31,-2,-1],[0,1,-40,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-37,-2,-1],[0,1,-35,-2,-1],[0,1,-28,-2,-1],[-1,1,-9,-1,0],[-1,3,4,0,0],[-1,6,21,2,1],[-2,13,50,7,2],[-3,22,62,9,3],[-5,37,66,10,3],[-8,69,74,12,3],[-14,100,77,13,4],[-27,118,77,13,4],[-41,130,77,13,4],[-46,137,77,13,4],[-49,130,77,13,4],[-50,116,74,12,3],[-49,100,66,10,3],[-45,82,61,9,3],[-36,63,48,7,2],[-22,43,19,2,1],[-12,23,-2,-1,0],[-4,3,-24,-2,-1],[3,-18,-55,-3,-1],[7,-38,-74,-2,-1],[9,-57,-81,-2,-1],[4,-77,-83,-2,-1],[-14,-95,-87,-2,-1],[-21,-111,-87,-2,-1],[-22,-125,-87,-2,-1],[-20,-132,-86,-2,-1],[-17,-126,-85,-2,-1],[-14,-118,-79,-2,-1],[-10,-106,-58,-3,-1],[-6,-92,-41,-2,-1],[-2,-64,-16,-1,0],[0,3,25,3,1],[-3,69,46,6,2],[-8,97,52,7,2],[-14,112,53,7,2],[-20,123,54,8,2],[-25,132,54,8,2],[-29,137,54,8,2],[-27,132,51,7,2],[-23,123,50,7,2],[-19,110,46,6,2],[-11,86,35,4,1],[-5,52,28,3,1],[-2,26,16,2,0],[-1,3,-11,-1,0],[-1,-21,-30,-2,-1],[-3,-47,-38,-2,-1],[-9,-81,-42,-2,-1],[-16,-105,-48,-3,-1],[-20,-118,-50,-3,-1],[-23,-127,-51,-3,-1],[-25,-132,-51,-3,-1],[-23,-126,-51,-3,-1],[-21,-116,-49,-3,-1],[-18,-104,-38,-2,-1],[-14,-92,-13,-1,0],[-10,-79,-3,0,0],[-6,-66,-1,0,0],[-1,-52,0,0,0],[2,-39,0,0,0],[4,-27,0,0,0],[5,-15,0,0,0],[5,-5,0,0,0],[5,0,0,0,0],[4,0,0,0,0],[4,0,0,0,0],[3,0,0,0,0],[2,0,0,0,0],[1,0,0,0,0],[1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},S3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,0,-1],[-1,0,0,-1,-1],[-2,-1,0,-1,-2],[-3,-1,0,-2,-4],[-5,-2,0,-3,-7],[-8,-2,1,-4,-10],[-12,-4,1,-6,-15],[-18,-5,2,-9,-21],[-24,-7,2,-12,-29],[-33,-9,3,-15,-39],[-45,-12,3,-19,-52],[-60,-16,4,-23,-68],[-76,-19,5,-27,-83],[-89,-22,5,-28,-96],[-101,-24,6,-29,-106],[-109,-26,6,-29,-114],[-101,-27,6,-30,-112],[-101,-28,6,-30,-113],[-99,-29,6,-30,-114],[-98,-29,6,-30,-114],[-97,-29,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-96,-30,6,-30,-114],[-96,-30,6,-30,-114],[-97,-30,6,-30,-114],[-99,-30,6,-28,-114],[-101,-30,6,-26,-114],[-106,-29,6,-23,-114],[-111,-29,6,-19,-113],[-115,-29,6,-13,-110],[-123,-28,6,-4,-107],[-118,-27,6,6,-96],[-112,-26,5,18,-81],[-105,-24,5,33,-62],[-98,-22,4,53,-39],[-91,-19,3,76,-11],[-85,-16,2,104,21],[-81,-12,1,129,49],[-79,-9,0,149,73],[-78,-6,-1,167,93],[-78,-4,-1,181,108],[-78,-2,-2,192,121],[-78,0,-2,201,131],[-78,1,-3,208,138],[-78,2,-3,212,144],[-78,2,-3,216,147],[-78,3,-3,218,150],[-78,3,-3,219,151],[-79,3,-3,220,152],[-79,3,-3,220,152],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-78,3,-3,221,153],[-78,3,-3,220,152],[-78,3,-3,220,152],[-78,3,-3,219,151],[-77,3,-3,217,150],[-76,3,-3,214,148],[-75,3,-3,211,145],[-73,3,-3,206,140],[-71,3,-3,199,135],[-68,3,-3,190,128],[-64,3,-3,179,119],[-59,3,-3,165,109],[-53,2,-3,149,97],[-46,2,-3,129,82],[-38,2,-2,106,66],[-30,1,-2,83,51],[-23,1,-2,64,38],[-17,1,-1,49,29],[-13,1,-1,36,21],[-9,0,-1,26,15],[-7,0,-1,19,11],[-5,0,0,13,7],[-3,0,0,8,5],[-2,0,0,5,3],[-1,0,0,3,2],[-1,0,0,2,1],[0,0,0,1,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},M3={step_ms:55,frames:[[0,0,0,0,0],[-20,0,0,-7,0],[-39,0,0,-51,7],[-68,1,0,-90,20],[-103,2,0,-96,22],[-126,3,0,-96,22],[-134,3,0,-96,22],[-128,3,0,-96,22],[-110,2,0,-96,22],[-81,2,0,-96,22],[-44,1,0,-95,20],[-16,0,0,-93,17],[-2,0,0,-89,12],[-3,0,0,-82,2],[-10,0,0,-82,2],[-32,0,0,-83,2],[-69,1,0,-84,3],[-103,2,0,-89,6],[-117,2,0,-101,16],[-125,3,0,-101,16],[-121,3,0,-101,16],[-111,2,0,-101,16],[-95,2,0,-101,16],[-71,1,0,-101,16],[-43,1,0,-101,16],[-20,0,0,-101,16],[-3,0,0,-101,16],[7,0,0,-101,16],[10,0,0,-101,16],[0,0,0,-101,16],[-29,1,0,-101,16],[-72,1,0,-101,16],[-102,2,0,-101,16],[-111,2,0,-101,16],[-104,2,0,-101,17],[-84,2,0,-101,17],[-50,1,0,-102,17],[-16,0,0,-102,18],[5,0,0,-103,18],[12,0,0,-103,19],[8,0,0,-104,20],[-5,0,0,-105,21],[-28,1,0,-106,22],[-57,1,0,-107,24],[-80,2,0,-108,25],[-92,2,0,-109,28],[-95,2,0,-111,30],[-86,2,0,-111,30],[-59,1,0,-111,30],[-17,1,0,-111,30],[10,0,0,-110,29],[18,0,0,-109,27],[9,0,0,-106,23],[-12,0,0,-100,15],[-49,1,0,-87,1],[-76,1,0,-87,1],[-92,2,0,-88,1],[-97,2,0,-88,3],[-89,2,0,-90,8],[-67,1,0,-96,22],[-42,1,0,-96,22],[-11,0,0,-96,22],[14,0,0,-96,22],[28,0,0,-96,22],[33,0,0,-96,22],[29,0,0,-96,22],[15,0,0,-95,22],[-7,0,0,-95,22],[-30,1,0,-94,21],[-44,1,0,-93,21],[-50,1,0,-90,20],[-49,1,0,-87,19],[-43,1,0,-83,17],[-31,0,0,-77,15],[-14,0,0,-69,12],[2,0,0,-58,9],[10,0,0,-44,6],[9,0,0,-25,2],[1,0,0,0,0],[0,0,0,0,0]]},w3={step_ms:50,frames:[[0,0,0,0,0],[4,0,1,7,29],[8,0,2,17,59],[11,1,1,21,76],[15,1,0,22,80],[19,1,-1,25,80],[22,2,-2,29,79],[24,2,-2,32,79],[26,2,-3,34,78],[28,3,-4,35,77],[31,3,-5,37,74],[35,3,-5,38,70],[38,3,-6,38,68],[41,4,-6,38,68],[45,4,-6,37,69],[48,4,-6,36,71],[52,4,-6,34,74],[55,4,-7,33,75],[59,4,-7,32,74],[63,4,-7,32,72],[65,4,-8,33,71],[67,5,-8,33,68],[70,5,-9,35,64],[73,5,-10,36,58],[77,6,-11,39,50],[81,6,-12,42,41],[84,7,-13,45,30],[87,8,-14,48,19],[91,9,-16,51,6],[94,10,-17,55,-9],[97,11,-19,58,-23],[99,12,-21,61,-36],[101,13,-23,62,-48],[103,14,-25,64,-59],[105,14,-27,65,-68],[105,15,-27,66,-73],[106,15,-28,66,-77],[107,16,-29,67,-84],[108,17,-32,69,-96],[107,18,-34,70,-103],[106,18,-35,71,-107],[104,19,-36,73,-109],[102,19,-36,75,-113],[99,19,-36,78,-118],[96,18,-36,81,-126],[92,18,-36,85,-134],[88,18,-36,89,-145],[84,18,-36,94,-156],[79,17,-34,98,-165],[75,16,-32,102,-173],[71,15,-29,105,-180],[67,13,-25,108,-184],[64,11,-20,110,-187],[61,9,-15,112,-190],[59,8,-11,114,-191],[57,7,-8,115,-193],[56,6,-5,115,-194],[56,5,-4,115,-195],[56,5,-3,115,-196],[56,5,-3,115,-197],[56,4,-1,114,-197],[56,3,2,114,-198],[57,2,7,113,-198],[57,0,12,112,-198],[57,-2,17,111,-198],[58,-3,20,110,-197],[58,-3,22,109,-196],[59,-4,22,108,-196],[59,-4,23,108,-195],[60,-4,23,107,-194],[61,-4,24,107,-193],[61,-5,25,106,-191],[62,-5,26,105,-189],[63,-6,27,104,-188],[64,-6,29,103,-186],[64,-7,31,102,-184],[65,-8,33,101,-182],[66,-9,36,100,-180],[66,-10,39,98,-179],[67,-11,41,97,-178],[67,-12,43,96,-177],[68,-12,45,95,-176],[68,-13,46,95,-175],[68,-13,47,94,-175],[69,-14,48,94,-174],[69,-14,49,93,-173],[69,-14,49,93,-172],[69,-14,49,93,-170],[69,-14,49,93,-169],[69,-14,49,93,-167],[68,-14,49,93,-165],[68,-14,48,94,-163],[68,-13,47,94,-161],[67,-13,47,95,-160],[67,-13,46,95,-159],[66,-12,44,96,-158],[65,-12,43,97,-158],[65,-11,41,98,-158],[64,-10,40,98,-159],[63,-10,39,99,-158],[61,-10,38,100,-154],[59,-9,37,101,-146],[57,-9,36,101,-135],[55,-9,36,100,-124],[53,-9,35,100,-116],[51,-9,35,99,-112],[49,-8,35,100,-111],[47,-8,35,100,-108],[45,-8,33,99,-100],[42,-7,31,96,-86],[39,-6,28,91,-65],[35,-5,24,83,-38],[30,-4,19,71,-3],[25,-2,14,56,14],[21,-1,10,42,27],[17,0,7,30,33],[12,0,5,20,36],[7,1,4,15,34],[2,1,3,13,18],[0,0,0,0,0]]},T3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,1,1],[-1,0,0,3,3],[-2,0,0,5,5],[-3,0,0,7,8],[-4,0,0,11,11],[-6,0,0,14,15],[-7,0,0,18,20],[-9,0,0,23,24],[-11,0,0,28,30],[-13,0,0,33,36],[-15,0,0,39,42],[-18,0,0,45,48],[-20,0,0,52,55],[-23,0,0,58,63],[-25,0,0,65,70],[-28,0,0,73,78],[-31,0,0,80,87],[-34,0,0,88,95],[-37,0,0,96,104],[-41,0,0,104,113],[-44,0,0,112,123],[-47,0,0,121,132],[-50,0,0,130,142],[-53,0,0,138,152],[-57,0,0,147,162],[-60,0,0,156,172],[-64,0,0,165,183],[-67,0,0,174,193],[-70,1,0,183,203],[-74,1,0,191,214],[-77,1,0,200,224],[-80,1,0,209,234],[-83,1,0,217,244],[-86,1,0,226,254],[-89,1,0,234,264],[-92,1,0,242,273],[-95,1,0,249,282],[-97,1,0,256,291],[-100,1,0,263,299],[-102,1,0,269,306],[-104,1,0,275,313],[-106,1,0,280,320],[-108,1,0,285,325],[-109,1,0,289,330],[-110,1,0,292,334],[-111,1,0,294,336],[-112,1,0,295,338],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,338],[-111,1,0,295,338],[-111,1,0,294,336],[-110,1,0,292,334],[-110,1,0,290,332],[-109,1,0,288,329],[-108,1,0,285,325],[-107,1,0,282,322],[-105,1,0,278,317],[-104,1,0,275,313],[-103,1,0,270,308],[-101,1,0,266,303],[-99,1,0,262,297],[-98,1,0,257,291],[-96,1,0,252,285],[-94,1,0,247,279],[-92,1,0,241,272],[-90,1,0,236,266],[-88,1,0,230,259],[-86,1,0,224,252],[-83,1,0,218,245],[-81,1,0,212,238],[-79,1,0,206,231],[-77,1,0,200,223],[-74,1,0,194,216],[-72,1,0,187,209],[-70,0,0,181,201],[-67,0,0,175,194],[-65,0,0,168,187],[-62,0,0,162,180],[-60,0,0,156,172],[-58,0,0,150,165],[-55,0,0,143,158],[-53,0,0,137,151],[-51,0,0,131,144],[-48,0,0,125,137],[-46,0,0,119,130],[-44,0,0,113,123],[-41,0,0,107,116],[-39,0,0,101,109],[-37,0,0,95,103],[-35,0,0,89,97],[-33,0,0,84,91],[-30,0,0,78,85],[-28,0,0,73,79],[-26,0,0,68,73],[-24,0,0,63,67],[-22,0,0,58,62],[-21,0,0,53,57],[-19,0,0,48,52],[-17,0,0,44,47],[-15,0,0,39,42],[-14,0,0,35,38],[-12,0,0,31,33],[-11,0,0,28,29],[-9,0,0,24,26],[-8,0,0,21,22],[-7,0,0,18,19],[-6,0,0,15,16],[-5,0,0,12,13],[-4,0,0,10,10],[-3,0,0,7,8],[-2,0,0,5,6],[-1,0,0,4,4],[-1,0,0,2,3],[-1,0,0,1,1],[0,0,0,1,1],[0,0,0,0,0],[0,0,0,0,0]]},E3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,0,-1,0],[0,-1,0,-1,-1],[0,-2,0,-2,-1],[0,-3,0,-3,-1],[0,-4,0,-4,-2],[0,-5,0,-6,-2],[0,-8,0,-9,-3],[0,-11,0,-13,-4],[0,-16,0,-18,-5],[0,-22,0,-26,-7],[1,-31,0,-34,-8],[1,-37,0,-40,-9],[1,-42,0,-44,-10],[1,-45,0,-46,-10],[1,-48,0,-48,-11],[2,-49,0,-50,-11],[2,-50,0,-50,-11],[2,-51,0,-51,-11],[2,-52,0,-51,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-53,0,-52,-10],[3,-53,0,-52,-10],[4,-53,0,-51,-9],[4,-53,0,-51,-7],[4,-53,0,-50,-5],[4,-53,0,-48,-1],[4,-53,0,-46,4],[5,-53,0,-43,12],[5,-53,0,-40,18],[5,-53,0,-39,22],[5,-53,0,-38,24],[5,-53,0,-37,26],[5,-52,0,-36,27],[5,-52,0,-36,27],[5,-52,0,-36,28],[5,-51,0,-35,28],[5,-51,0,-35,28],[5,-50,0,-34,29],[5,-48,0,-33,29],[5,-45,0,-32,29],[5,-41,0,-29,30],[5,-35,0,-26,30],[5,-26,0,-22,31],[5,-12,0,-15,32],[5,7,0,-5,34],[5,20,0,2,36],[5,30,1,7,37],[5,36,1,10,38],[5,40,1,12,38],[5,42,1,14,38],[5,44,1,14,38],[5,45,1,15,38],[5,46,1,15,38],[5,46,1,15,37],[5,47,1,15,36],[4,47,1,15,34],[4,47,1,14,31],[4,47,1,12,27],[4,47,1,10,22],[4,47,1,8,13],[4,47,2,3,1],[4,47,2,-1,-11],[4,47,2,-3,-19],[4,47,2,-5,-25],[4,47,2,-6,-28],[4,47,2,-7,-31],[4,47,3,-8,-33],[4,47,3,-8,-34],[4,46,3,-8,-35],[4,46,3,-8,-35],[4,46,4,-9,-35],[4,46,4,-9,-36],[3,45,4,-9,-36],[3,45,5,-9,-36],[2,44,5,-10,-36],[1,43,5,-10,-37],[0,41,5,-11,-37],[-2,39,5,-11,-37],[-5,36,6,-12,-37],[-8,32,6,-12,-37],[-12,27,6,-12,-37],[-15,20,6,-12,-37],[-20,11,6,-12,-37],[-24,-2,6,-12,-37],[-27,-15,6,-12,-37],[-30,-24,6,-12,-37],[-34,-31,6,-12,-36],[-36,-36,7,-11,-36],[-38,-40,7,-11,-35],[-39,-43,7,-11,-35],[-40,-45,7,-11,-33],[-41,-47,7,-10,-31],[-42,-48,7,-9,-29],[-43,-49,7,-8,-24],[-44,-49,7,-5,-17],[-44,-50,7,-2,-8],[-45,-50,7,1,-1],[-45,-50,7,2,4],[-46,-50,7,4,7],[-46,-51,7,6,9],[-46,-51,7,8,11],[-47,-51,7,11,12],[-47,-51,7,16,14],[-47,-51,6,23,16],[-47,-51,6,28,18],[-47,-51,6,31,19],[-47,-51,6,33,19],[-47,-51,6,34,20],[-47,-51,6,34,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-46,-51,6,35,20],[-46,-51,6,35,20],[-46,-50,6,35,20],[-45,-50,6,35,20],[-45,-50,6,35,20],[-44,-49,6,35,20],[-43,-48,6,35,20],[-42,-47,6,35,20],[-41,-46,6,35,20],[-38,-43,6,35,20],[-35,-40,6,35,20],[-32,-36,6,35,20],[-30,-29,6,35,20],[-27,-20,6,34,20],[-23,-8,6,34,20],[-21,9,6,33,20],[-18,21,6,32,19],[-14,30,6,30,19],[-13,36,6,27,18],[-11,41,6,23,17],[-10,44,7,17,16],[-9,47,7,9,14],[-8,48,8,-3,11],[-8,49,8,-11,9],[-7,50,9,-17,8],[-6,51,9,-21,7],[-6,51,9,-24,6],[-5,52,9,-25,6],[-5,52,9,-27,6],[-5,52,9,-27,6],[-4,52,10,-28,5],[-4,52,10,-28,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,6],[-3,52,10,-29,6],[-3,51,10,-28,8],[-3,51,10,-27,11],[-3,50,9,-25,18],[-3,49,9,-22,24],[-3,48,9,-21,28],[-3,46,9,-20,29],[-3,43,9,-20,30],[-3,39,9,-20,30],[-3,34,8,-20,30],[-3,26,7,-20,30],[-3,19,6,-20,30],[-3,13,5,-20,30],[-3,9,3,-20,30],[-3,7,2,-20,30],[-3,5,2,-20,30],[-4,3,1,-20,30],[-4,2,1,-20,29],[-4,2,0,-19,29],[-4,1,0,-17,27],[-4,1,0,-12,24],[-3,1,0,-6,16],[-3,0,0,-3,7],[-3,0,0,-1,3],[-3,0,0,-1,1],[-2,0,0,0,1],[-2,0,0,0,0],[-2,0,0,0,0],[-1,0,0,0,0],[-1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},A3={step_ms:61,frames:[[0,0,0,0,0],[0,0,1,0,0],[0,0,2,0,0],[-1,0,3,0,-1],[-1,0,4,-1,-2],[-1,0,4,-2,-5],[-2,0,5,-4,-10],[-3,0,5,-8,-18],[-5,0,6,-14,-30],[-8,0,6,-23,-47],[-9,0,7,-35,-71],[-10,0,8,-52,-101],[-11,0,10,-77,-141],[-10,0,15,-115,-190],[-11,0,24,-154,-234],[-13,0,34,-179,-263],[-15,0,42,-195,-284],[-18,0,48,-206,-299],[-21,0,53,-212,-309],[-24,0,56,-217,-316],[-26,0,57,-219,-321],[-27,0,58,-221,-323],[-28,0,58,-222,-325],[-26,0,59,-200,-293],[-24,0,58,-177,-261],[-21,0,57,-155,-228],[-18,0,54,-132,-196],[-15,0,49,-110,-163],[-12,0,42,-88,-131],[-9,0,32,-66,-99],[-6,0,19,-45,-66],[-3,0,8,-23,-33],[0,0,0,0,0]]},R3={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,0,-1],[2,0,1,0,-4],[5,0,3,-1,-7],[8,0,5,-1,-8],[10,0,8,-1,-8],[9,0,12,-1,-10],[-2,0,18,-1,-11],[-23,0,24,-1,-11],[-39,0,31,-1,-11],[-56,0,39,-1,-12],[-58,0,46,-1,-12],[-53,0,52,-1,-12],[-48,0,57,-1,-12],[-44,0,61,-1,-12],[-40,0,65,-1,-12],[-38,0,67,-1,-12],[-36,0,68,-1,-12],[-35,0,69,-1,-12],[-33,0,70,0,-12],[-30,0,71,0,-12],[-25,0,72,1,-12],[-19,0,76,4,-11],[-11,0,82,9,-9],[-1,0,86,12,-7],[14,0,91,17,-5],[37,0,104,30,2],[67,0,118,49,13],[97,0,125,60,20],[127,0,129,68,28],[152,0,136,82,46],[170,0,139,93,69],[173,0,141,100,81],[175,0,141,105,92],[182,0,142,115,110],[187,0,142,122,122],[189,0,141,125,128],[189,0,140,127,131],[190,0,138,130,136],[187,0,136,132,139],[182,0,132,133,140],[175,0,128,133,141],[163,0,122,133,141],[151,0,116,133,142],[135,0,109,133,142],[107,0,101,133,142],[73,0,93,133,142],[51,0,86,133,142],[34,0,80,133,142],[14,0,74,133,142],[0,0,70,133,142],[-7,0,59,121,128],[-11,0,48,108,114],[-14,0,39,95,100],[-14,0,31,82,86],[-14,0,22,70,72],[-13,0,15,56,58],[-10,0,10,42,44],[-5,0,8,28,29],[-3,0,3,14,14],[0,0,0,0,0]]},C3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,-1,0,1],[-3,0,-1,1,4],[-7,0,-2,2,9],[-12,0,-4,4,17],[-21,0,-5,8,30],[-32,0,-7,15,47],[-46,0,-10,24,70],[-62,0,-12,36,96],[-79,0,-14,50,126],[-97,0,-17,65,156],[-114,0,-21,79,186],[-129,0,-26,93,213],[-142,0,-33,105,236],[-152,0,-41,115,254],[-160,0,-52,123,269],[-167,0,-65,128,279],[-170,0,-79,131,285],[-172,0,-92,132,288],[-172,0,-103,132,287],[-171,0,-113,131,285],[-169,0,-120,128,281],[-165,0,-125,124,273],[-159,0,-128,118,262],[-151,0,-131,109,247],[-142,0,-133,98,228],[-130,0,-135,86,206],[-117,0,-136,72,182],[-105,0,-138,59,159],[-95,0,-139,49,141],[-87,0,-140,40,126],[-81,0,-141,34,114],[-77,0,-142,30,106],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,104],[-76,0,-142,29,105],[-77,0,-141,30,106],[-79,0,-141,31,109],[-82,0,-140,35,116],[-88,0,-138,40,127],[-96,0,-136,48,141],[-106,0,-134,59,160],[-118,0,-132,72,183],[-132,0,-129,87,209],[-145,0,-127,102,235],[-156,0,-124,114,257],[-165,0,-121,124,274],[-172,0,-117,133,288],[-178,0,-111,139,299],[-182,0,-104,145,308],[-185,0,-94,149,315],[-187,0,-81,154,321],[-189,0,-67,158,326],[-190,0,-53,162,331],[-190,0,-40,165,334],[-190,0,-29,168,335],[-189,0,-20,170,335],[-188,0,-13,171,335],[-186,0,-7,170,333],[-184,0,-3,169,331],[-181,0,-1,167,326],[-177,0,1,163,318],[-172,0,3,157,307],[-164,0,4,149,293],[-155,0,5,139,275],[-145,0,7,128,256],[-135,0,8,118,237],[-115,0,8,99,202],[-97,0,8,82,169],[-80,0,7,67,140],[-65,0,7,54,113],[-52,0,6,43,90],[-41,0,5,34,71],[-31,0,4,25,53],[-20,0,3,17,35],[-10,0,1,8,18],[0,0,0,0,0]]},P3={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,-3,2],[3,0,0,-7,3],[5,0,0,-10,4],[8,0,0,-14,5],[12,0,0,-17,5],[15,0,0,-20,4],[18,0,0,-23,4],[20,0,0,-26,3],[22,0,0,-29,1],[24,-1,0,-32,-1],[26,-1,0,-34,-3],[27,-1,0,-37,-6],[29,-1,0,-39,-8],[30,-1,0,-41,-11],[31,-1,0,-43,-15],[32,-1,0,-46,-18],[33,-1,0,-50,-22],[34,-1,0,-53,-26],[35,-1,0,-54,-30],[35,-1,0,-54,-34],[36,-1,0,-55,-39],[36,-1,0,-57,-43],[36,-1,0,-58,-48],[36,-1,0,-59,-53],[35,-1,0,-59,-58],[35,-1,0,-59,-63],[34,0,0,-60,-68],[33,0,0,-60,-74],[32,0,0,-60,-79],[30,0,0,-60,-85],[28,0,0,-59,-90],[25,0,0,-58,-94],[22,0,0,-56,-99],[18,0,0,-54,-105],[12,0,0,-52,-112],[5,0,0,-50,-120],[-4,0,0,-46,-130],[-12,0,0,-43,-142],[-20,0,0,-39,-155],[-27,1,0,-35,-167],[-35,1,0,-30,-179],[-42,1,0,-26,-190],[-50,1,1,-20,-201],[-58,1,1,-15,-211],[-65,1,1,-10,-220],[-73,1,1,-5,-229],[-82,1,1,-1,-237],[-91,1,1,3,-245],[-100,1,1,7,-253],[-112,1,1,10,-262],[-123,1,1,12,-270],[-131,1,1,14,-278],[-137,1,1,16,-286],[-141,1,1,18,-292],[-145,1,1,20,-298],[-148,1,1,22,-303],[-151,1,1,24,-307],[-153,2,1,25,-309],[-154,2,1,26,-312],[-155,2,1,28,-315],[-156,2,1,30,-318],[-157,2,1,32,-321],[-157,2,1,33,-323],[-157,2,1,35,-325],[-156,2,1,37,-327],[-156,2,1,39,-329],[-155,2,1,40,-331],[-154,2,1,42,-332],[-152,2,1,43,-333],[-151,2,1,44,-333],[-149,2,1,46,-333],[-147,2,1,47,-333],[-144,2,1,48,-333],[-141,2,1,48,-332],[-138,2,1,49,-331],[-134,2,1,50,-330],[-129,2,1,51,-329],[-124,2,1,51,-328],[-118,2,1,52,-327],[-111,2,1,53,-326],[-100,2,1,53,-324],[-90,2,1,54,-323],[-82,2,1,54,-322],[-75,2,1,54,-320],[-68,2,1,55,-319],[-62,2,1,54,-316],[-56,2,1,54,-314],[-51,2,1,54,-311],[-45,2,1,53,-309],[-40,3,1,52,-307],[-36,2,1,46,-274],[-33,2,1,40,-242],[-29,2,1,34,-211],[-26,2,1,29,-180],[-22,1,0,23,-149],[-18,1,0,18,-119],[-14,1,0,14,-90],[-10,0,0,9,-60],[-5,0,0,4,-30],[0,0,0,0,0]]},L3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,1,-3],[-4,0,0,3,-11],[-9,0,0,7,-24],[-17,0,0,13,-42],[-26,0,0,20,-62],[-37,0,0,30,-84],[-49,0,0,41,-107],[-63,0,0,53,-129],[-77,0,0,67,-149],[-92,0,0,82,-167],[-108,0,0,98,-181],[-123,0,0,114,-191],[-137,0,0,131,-197],[-151,0,0,146,-200],[-162,0,0,160,-200],[-173,0,0,172,-198],[-181,0,0,183,-195],[-187,0,0,190,-192],[-190,0,0,195,-190],[-172,0,0,177,-170],[-153,0,0,157,-151],[-134,0,0,138,-132],[-115,0,0,118,-114],[-96,0,0,98,-95],[-77,0,0,79,-76],[-57,0,0,59,-57],[-38,0,0,39,-38],[-19,0,0,20,-19],[0,0,0,0,0]]},D3={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[1,0,0,0,0],[2,0,1,0,0],[2,0,1,0,0],[4,0,3,0,0],[6,0,4,0,0],[9,0,7,0,0],[16,0,11,0,0],[24,0,17,0,0],[35,0,24,0,0],[56,0,34,0,0],[91,0,46,0,0],[120,0,58,0,0],[144,0,73,0,0],[149,0,87,0,0],[157,0,101,0,0],[163,0,110,0,0],[170,0,119,0,0],[175,0,126,0,0],[179,0,131,0,0],[183,0,134,0,0],[186,0,136,0,0],[188,0,138,0,0],[189,0,139,0,0],[190,0,140,0,0],[190,0,140,0,0],[190,0,141,-1,-1],[187,0,141,-1,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[185,0,141,-2,-2],[184,0,140,-2,-3],[181,0,139,-3,-4],[178,0,137,-4,-4],[174,0,134,-4,-5],[168,0,130,-8,-9],[157,0,125,-15,-18],[148,0,121,-19,-23],[133,0,115,-28,-32],[112,0,109,-48,-50],[103,0,102,-59,-59],[97,0,98,-63,-62],[93,0,93,-68,-64],[92,0,90,-73,-67],[92,0,87,-78,-70],[92,0,85,-80,-71],[79,0,73,-72,-64],[67,0,62,-65,-57],[55,0,51,-57,-50],[44,0,41,-49,-43],[35,0,32,-40,-36],[26,0,24,-32,-28],[18,0,16,-24,-21],[11,0,10,-16,-14],[6,0,5,-8,-7],[0,0,0,0,0]]},N3={step_ms:92,frames:[[0,0,0,0,0],[-3,2,-2,14,55],[-4,3,-2,20,76],[-4,3,-3,26,93],[-3,4,-3,31,105],[-2,4,-3,35,110],[0,5,-4,39,112],[3,5,-4,42,110],[5,5,-4,45,107],[8,5,-4,47,104],[11,6,-4,49,99],[14,6,-3,51,95],[18,6,-3,53,91],[21,6,-3,54,87],[24,6,-3,55,83],[27,7,-3,56,80],[30,7,-3,57,76],[32,7,-3,58,72],[35,7,-3,59,68],[38,7,-3,59,64],[40,7,-3,60,61],[43,8,-3,61,57],[45,8,-3,61,53],[48,8,-3,62,49],[50,8,-3,63,45],[53,8,-3,63,40],[55,8,-3,64,36],[57,9,-3,64,32],[59,9,-3,65,28],[60,9,-3,65,23],[62,9,-3,66,19],[64,9,-2,66,14],[66,9,-2,67,9],[67,9,-2,67,5],[69,9,-2,68,0],[70,9,-2,69,-5],[72,10,-2,69,-10],[73,10,-2,70,-16],[75,10,-2,71,-21],[76,10,-2,72,-26],[78,10,-2,72,-32],[79,10,-2,73,-37],[80,10,-2,74,-43],[82,10,-2,75,-49],[83,10,-2,76,-54],[84,11,-2,77,-60],[85,11,-2,78,-65],[86,11,-2,80,-71],[87,11,-2,81,-76],[89,11,-2,82,-82],[90,11,-2,84,-88],[91,11,-2,85,-92],[91,11,-2,87,-97],[92,11,-2,89,-101],[93,11,-1,90,-106],[94,12,-1,92,-110],[95,12,-1,94,-115],[95,12,-1,96,-119],[96,12,-1,98,-124],[97,12,-1,101,-128],[98,12,-1,103,-133],[98,12,-1,105,-137],[99,12,-1,108,-142],[100,13,-1,110,-146],[100,13,-1,112,-150],[101,13,-1,115,-155],[102,13,-1,117,-159],[102,13,0,120,-163],[103,13,0,122,-167],[104,13,0,124,-172],[105,13,0,126,-176],[105,13,0,129,-180],[106,13,0,131,-184],[106,14,0,133,-188],[107,14,0,135,-191],[107,14,0,137,-194],[108,14,0,138,-198],[108,14,0,140,-201],[109,14,0,142,-204],[109,14,0,144,-207],[109,14,1,146,-210],[110,14,1,147,-212],[110,14,1,149,-215],[110,14,1,151,-217],[111,14,1,152,-220],[111,13,0,153,-222],[111,13,0,152,-224],[111,13,0,149,-225],[111,12,0,144,-226],[111,11,-1,135,-227],[111,10,-1,123,-227],[110,9,-1,109,-226],[108,8,-2,93,-228],[107,7,-2,76,-220],[99,6,-3,59,-186],[85,5,-3,45,-117],[64,5,-4,33,-43],[35,4,-4,26,-9],[7,4,-4,23,5],[0,0,0,0,0]]},I3={step_ms:50,frames:[[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0]]},F3={step_ms:50,frames:[[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,-1,-2,-1],[0,-2,-1,-3,-1],[0,-3,-1,-5,-2],[1,-5,-2,-7,-3],[1,-6,-3,-9,-3],[1,-8,-3,-11,-4],[1,-10,-4,-13,-5],[1,-12,-5,-15,-6],[1,-14,-6,-18,-7],[2,-16,-7,-20,-8],[2,-19,-8,-23,-9],[2,-21,-9,-25,-10],[2,-24,-11,-28,-10],[2,-27,-12,-30,-11],[3,-30,-13,-33,-12],[3,-34,-15,-35,-13],[3,-37,-16,-37,-13],[3,-41,-18,-38,-14],[3,-45,-20,-40,-14],[3,-49,-21,-41,-14],[3,-53,-23,-41,-14],[3,-58,-25,-42,-14],[3,-63,-27,-42,-14],[4,-68,-29,-41,-14],[4,-73,-31,-40,-14],[4,-78,-32,-39,-13],[4,-84,-34,-37,-12],[4,-90,-36,-35,-12],[4,-96,-38,-32,-11],[4,-103,-40,-28,-9],[4,-109,-43,-23,-8],[4,-116,-45,-18,-6],[4,-123,-48,-12,-4],[4,-130,-51,-6,-2],[5,-137,-54,2,0],[5,-144,-58,10,2],[6,-151,-62,19,5],[6,-158,-66,29,8],[7,-163,-72,38,11],[8,-168,-77,47,14],[9,-172,-82,56,18],[10,-175,-87,65,21],[11,-178,-91,72,25],[11,-181,-96,80,28],[12,-183,-100,87,32],[13,-185,-103,93,35],[14,-186,-107,99,38],[15,-187,-110,104,42],[15,-188,-113,109,44],[16,-189,-115,113,47],[17,-189,-117,117,50],[17,-190,-119,120,52],[17,-190,-120,123,53],[18,-191,-121,125,55],[18,-191,-122,127,56],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-122,127,56],[18,-190,-122,126,56],[17,-190,-121,125,55],[17,-189,-120,124,54],[16,-188,-118,122,53],[16,-188,-117,120,52],[15,-186,-115,117,50],[15,-185,-113,114,49],[14,-184,-111,111,47],[13,-182,-109,108,45],[12,-180,-106,104,44],[11,-178,-103,100,42],[11,-176,-101,96,40],[10,-173,-98,92,38],[9,-171,-95,88,36],[8,-167,-92,83,34],[7,-164,-89,79,32],[6,-161,-85,74,30],[6,-157,-82,69,28],[5,-154,-79,65,26],[5,-149,-76,61,24],[4,-145,-73,56,22],[3,-141,-70,53,21],[3,-136,-68,49,19],[3,-132,-65,45,18],[2,-127,-62,42,17],[2,-123,-60,40,16],[2,-119,-57,37,15],[1,-114,-55,35,14],[1,-110,-53,34,14],[1,-106,-51,33,13],[1,-102,-49,32,13],[0,-98,-47,31,13],[0,-95,-44,31,13],[0,-91,-42,31,13],[0,-87,-41,32,13],[-1,-83,-39,33,14],[-1,-79,-37,34,14],[-1,-76,-36,35,15],[-1,-72,-34,36,16],[-2,-69,-32,38,16],[-2,-65,-31,40,17],[-2,-62,-29,42,18],[-3,-59,-28,44,20],[-3,-56,-26,47,21],[-3,-53,-25,49,22],[-4,-50,-24,52,24],[-4,-47,-22,55,25],[-4,-44,-21,57,26],[-5,-41,-20,60,28],[-5,-38,-18,63,30],[-5,-35,-17,66,31],[-6,-33,-16,69,33],[-6,-30,-14,72,34],[-6,-28,-13,74,36],[-7,-25,-12,77,37],[-7,-23,-11,80,39],[-7,-20,-10,82,40],[-7,-18,-9,85,42],[-8,-15,-7,87,43],[-8,-13,-6,89,44],[-8,-11,-5,91,46],[-8,-9,-4,93,47],[-9,-6,-3,94,48],[-9,-4,-2,96,49],[-9,-2,-1,97,49],[-9,0,0,98,50],[-9,2,1,99,50],[-9,4,2,99,50],[-9,7,3,99,50],[-9,9,4,99,50],[-9,11,5,98,50],[-9,13,6,98,50],[-9,15,7,97,49],[-9,17,9,96,48],[-9,19,10,94,48],[-8,21,11,93,47],[-8,24,12,91,46],[-8,26,13,89,45],[-8,28,14,87,43],[-7,30,15,85,42],[-7,33,16,82,41],[-7,35,17,80,39],[-6,37,18,77,38],[-6,40,19,75,37],[-6,42,20,72,35],[-6,44,22,69,34],[-5,47,23,67,32],[-5,49,24,64,31],[-5,52,25,61,29],[-4,55,26,58,28],[-4,57,27,56,26],[-4,60,29,53,25],[-3,63,30,51,24],[-3,65,31,48,22],[-3,68,33,46,21],[-2,71,34,43,20],[-2,74,35,41,19],[-2,77,37,39,18],[-2,80,38,37,17],[-1,84,39,36,16],[-1,87,41,34,16],[-1,90,42,33,15],[-1,94,44,32,14],[0,97,45,31,14],[0,100,47,30,14],[0,103,49,30,14],[0,107,51,30,13],[1,111,53,30,13],[1,114,54,31,14],[1,118,56,31,14],[1,107,50,27,12],[1,94,44,23,10],[1,82,39,19,9],[0,71,33,15,7],[0,59,27,12,6],[0,48,21,9,4],[0,36,16,7,3],[0,24,11,4,2],[0,12,5,2,1],[0,0,0,0,0]]},U3={step_ms:50,frames:[[0,0,0,0,0],[-2,0,-14,1,2],[-4,0,-28,2,4],[-6,0,-42,2,5],[-7,0,-56,3,6],[-8,0,-69,3,6],[-9,0,-82,2,6],[-9,0,-94,2,6],[-9,0,-105,2,5],[-10,0,-116,2,4],[-10,0,-125,1,3],[-10,0,-134,1,3],[-10,0,-141,1,2],[-11,0,-142,1,2],[-11,0,-142,1,2],[-11,0,-141,1,2],[-11,0,-138,1,3],[-12,0,-134,1,5],[-12,0,-129,2,6],[-13,0,-122,2,9],[-13,0,-115,3,11],[-13,0,-106,4,14],[-14,0,-95,4,16],[-14,0,-83,5,20],[-14,0,-71,6,24],[-15,0,-57,6,27],[-15,0,-42,7,28],[-15,0,-27,7,29],[-14,0,-12,8,29],[-14,0,5,8,27],[-13,0,21,9,25],[-12,0,37,9,22],[-12,0,57,8,19],[-10,0,69,7,15],[-9,0,80,5,10],[-8,0,90,3,6],[-6,0,99,1,1],[-5,0,107,-2,-3],[-4,0,114,-4,-8],[-2,0,119,-7,-13],[0,0,124,-10,-17],[3,0,127,-13,-22],[5,0,127,-16,-26],[7,0,127,-19,-30],[8,0,126,-21,-34],[10,0,125,-23,-36],[11,0,122,-24,-38],[11,0,119,-24,-38],[10,0,114,-23,-38],[10,0,107,-22,-36],[9,0,98,-19,-35],[7,0,87,-16,-31],[5,0,75,-12,-27],[3,0,61,-8,-23],[0,0,46,-5,-19],[-1,0,30,-2,-15],[-3,0,14,0,-12],[-4,0,-4,2,-10],[-5,0,-21,3,-8],[-5,0,-37,2,-8],[-5,0,-51,2,-9],[-4,0,-64,1,-9],[-4,0,-74,0,-11],[-3,0,-82,-1,-12],[-2,0,-89,-3,-15],[-1,0,-93,-4,-17],[0,0,-96,-6,-19],[1,0,-98,-7,-21],[2,0,-98,-8,-23],[3,0,-97,-9,-24],[3,0,-95,-9,-24],[3,0,-91,-9,-24],[2,0,-87,-7,-22],[1,0,-82,-6,-20],[-1,0,-76,-3,-17],[-2,0,-71,-1,-13],[-4,0,-66,1,-9],[-7,0,-61,4,-4],[-9,0,-56,6,0],[-11,0,-50,8,5],[-13,0,-43,9,10],[-15,0,-35,10,14],[-17,0,-24,11,18],[-18,0,-12,11,21],[-19,0,3,10,23],[-19,0,18,10,23],[-19,0,33,9,23],[-18,0,47,8,23],[-18,0,61,7,23],[-17,0,73,6,22],[-17,0,83,5,20],[-16,0,92,4,18],[-15,0,99,4,17],[-14,0,106,3,14],[-13,0,111,2,12],[-12,0,116,1,10],[-11,0,121,0,8],[-10,0,125,-1,6],[-9,0,128,-2,3],[-8,0,131,-3,1],[-7,0,134,-4,-1],[-6,0,136,-5,-3],[-5,0,139,-6,-5],[-4,0,141,-7,-7],[-3,0,142,-8,-9],[-2,0,142,-9,-11],[-2,0,142,-10,-12],[-1,0,141,-10,-13],[-1,0,140,-10,-14],[-1,0,137,-10,-14],[-1,0,133,-9,-13],[-2,0,128,-8,-12],[-3,0,122,-6,-10],[-4,0,115,-4,-7],[-6,0,108,-2,-4],[-8,0,101,0,0],[-10,0,94,2,4],[-12,0,86,4,8],[-14,0,76,6,13],[-16,0,66,7,17],[-18,0,53,8,22],[-19,0,40,8,25],[-21,0,25,8,28],[-22,0,9,8,31],[-22,0,-6,8,32],[-22,0,-21,8,33],[-22,0,-34,8,33],[-22,0,-46,8,32],[-22,0,-56,8,30],[-21,0,-64,8,28],[-20,0,-71,8,26],[-19,0,-77,8,23],[-18,0,-81,8,20],[-16,0,-83,8,18],[-15,0,-83,8,15],[-14,0,-83,8,13],[-13,0,-83,8,10],[-12,0,-83,7,8],[-12,0,-82,7,6],[-11,0,-82,6,4],[-10,0,-80,6,3],[-10,0,-77,6,2],[-10,0,-72,6,2],[-10,0,-66,7,3],[-11,0,-58,8,5],[-12,0,-51,9,8],[-12,0,-43,10,11],[-13,0,-34,10,15],[-13,0,-25,11,18],[-14,0,-15,11,20],[-14,0,-2,10,22],[-14,0,9,9,22],[-14,0,20,8,22],[-13,0,29,7,21],[-13,0,39,7,20],[-13,0,48,6,19],[-12,0,57,5,18],[-12,0,65,4,16],[-11,0,73,3,14],[-10,0,80,2,11],[-9,0,86,1,8],[-9,0,92,0,4],[-8,0,96,-1,0],[-7,0,100,-2,-3],[-6,0,103,-3,-6],[-6,0,106,-4,-9],[-5,0,108,-5,-11],[-4,0,109,-5,-13],[-4,0,109,-6,-14],[-3,0,115,-6,-15],[-2,0,121,-7,-17],[-3,0,111,-7,-16],[-3,0,101,-6,-15],[-3,0,90,-5,-14],[-3,0,79,-4,-12],[-3,0,67,-3,-10],[-3,0,54,-2,-8],[-3,0,41,-1,-5],[-2,0,28,-1,-3],[-1,0,14,0,-1],[0,0,0,0,0]]},O3={step_ms:50,frames:[[0,0,0,0,0],[-5,0,0,7,-1],[-8,0,0,12,0],[-12,0,0,14,2],[-20,0,0,10,11],[-30,0,0,-1,23],[-40,0,0,-8,45],[-49,0,0,-13,58],[-56,0,0,-17,73],[-62,0,0,-24,87],[-67,0,0,-35,99],[-73,0,0,-51,122],[-77,0,0,-62,131],[-76,0,0,-75,142],[-76,0,0,-79,142],[-75,0,0,-79,139],[-72,0,-1,-76,135],[-67,0,-1,-67,125],[-58,0,-1,-51,105],[-47,0,-1,-29,91],[-35,0,0,-6,64],[-29,0,0,6,57],[-23,0,0,15,49],[-13,0,0,30,27],[-2,0,1,46,17],[5,0,1,54,10],[8,0,2,53,11],[10,0,2,53,14],[10,0,2,50,19],[10,0,3,46,24],[6,0,3,35,45],[-1,0,4,22,58],[-11,0,4,6,82],[-20,0,5,-9,97],[-26,0,6,-18,108],[-31,0,6,-25,119],[-40,0,7,-37,130],[-50,0,8,-51,144],[-60,0,9,-63,152],[-67,0,9,-68,158],[-71,0,10,-68,158],[-73,0,10,-66,157],[-74,0,10,-62,155],[-74,0,11,-51,150],[-72,0,10,-37,138],[-66,0,9,-19,128],[-60,0,9,-2,113],[-55,0,8,11,103],[-49,0,7,22,93],[-42,0,7,33,83],[-33,0,6,47,69],[-22,0,5,59,49],[-12,0,4,67,38],[-8,0,4,69,26],[-5,0,3,70,19],[0,0,3,70,9],[3,0,3,71,4],[1,0,2,70,4],[-2,0,2,70,5],[-6,0,2,69,8],[-11,0,2,68,13],[-18,0,2,65,23],[-29,0,3,57,32],[-41,0,4,44,51],[-54,0,4,26,65],[-65,0,5,7,82],[-73,0,5,-7,93],[-78,0,5,-20,103],[-83,0,5,-33,112],[-89,0,5,-51,123],[-93,0,5,-67,135],[-94,0,5,-79,140],[-94,0,4,-84,144],[-93,0,4,-85,145],[-89,0,3,-84,144],[-82,0,1,-81,142],[-70,0,0,-71,137],[-57,0,-1,-58,125],[-46,0,-2,-47,117],[-40,0,-3,-41,109],[-32,0,-3,-33,97],[-18,0,-4,-18,85],[-7,0,-5,-4,64],[2,0,-5,10,50],[8,0,-5,23,30],[8,0,-5,34,21],[7,0,-5,41,14],[6,0,-5,48,7],[3,0,-5,55,4],[-3,0,-4,63,3],[-12,0,-4,67,5],[-21,0,-3,67,13],[-29,0,-3,65,21],[-38,0,-2,62,29],[-47,0,-2,51,39],[-55,0,-2,36,58],[-61,0,-2,21,73],[-66,0,-2,7,86],[-69,0,-2,-7,98],[-71,0,-2,-21,111],[-71,0,-2,-37,125],[-67,0,-3,-54,140],[-58,0,-4,-68,147],[-50,0,-5,-75,149],[-43,0,-5,-77,149],[-35,0,-5,-76,144],[-27,0,-6,-72,138],[-20,0,-6,-67,132],[-13,0,-6,-60,125],[-6,0,-7,-51,118],[-2,0,-7,-40,111],[2,0,-7,-29,99],[5,0,-6,-15,78],[6,0,-6,0,58],[7,0,-6,16,46],[4,0,-6,34,32],[-2,0,-6,49,18],[-7,0,-6,61,13],[-11,0,-6,67,10],[-19,0,-5,70,9],[-31,0,-5,69,14],[-43,0,-4,68,28],[-52,0,-3,59,44],[-58,0,-3,43,56],[-63,0,-2,29,66],[-67,0,-2,17,79],[-69,0,-2,3,90],[-69,0,-2,-17,107],[-69,0,-1,-36,120],[-67,0,-1,-49,126],[-62,0,-1,-57,133],[-55,0,-2,-64,138],[-48,0,-2,-70,139],[-39,0,-2,-74,140],[-26,0,-3,-71,135],[-10,0,-3,-66,127],[3,0,-3,-60,120],[7,0,-4,-54,109],[9,0,-4,-42,102],[10,0,-4,-24,86],[10,0,-4,-4,64],[9,0,-4,16,45],[7,0,-4,34,33],[3,0,-4,50,26],[-3,0,-4,63,16],[-10,0,-4,71,6],[-20,0,-4,75,3],[-30,0,-4,78,3],[-40,0,-4,78,8],[-49,0,-4,72,18],[-55,0,-4,61,29],[-57,0,-4,60,26],[-57,0,-3,56,24],[-56,0,-3,49,24],[-54,0,-2,43,26],[-51,0,-2,36,26],[-46,0,-1,30,25],[-38,0,-1,23,22],[-29,0,0,16,17],[-16,0,0,8,10],[0,0,0,0,0]]},k3={step_ms:50,frames:[[0,0,0,0,0],[-3,0,1,1,-1],[-5,0,3,6,-5],[-2,0,7,20,-16],[1,0,10,33,-25],[12,0,14,54,-40],[35,0,22,88,-66],[46,0,26,110,-84],[50,0,27,118,-94],[65,0,32,119,-102],[98,0,44,112,-110],[127,0,55,94,-101],[141,0,60,81,-90],[147,0,66,65,-73],[154,0,75,36,-44],[145,0,82,17,-24],[140,0,85,12,-16],[136,0,86,11,-15],[123,0,87,8,-11],[94,0,91,2,-5],[77,0,93,0,-4],[64,0,94,-1,-4],[39,0,95,-3,-3],[24,0,94,-3,-4],[20,0,94,-2,-5],[19,0,94,-1,-5],[19,0,92,1,-7],[23,0,89,10,-12],[28,0,87,20,-19],[37,0,84,39,-33],[59,0,77,70,-59],[87,0,68,92,-85],[99,0,64,99,-96],[103,0,63,101,-100],[116,0,58,102,-110],[141,0,42,84,-124],[154,0,34,66,-123],[156,0,28,59,-116],[155,0,13,64,-89],[137,0,2,50,-52],[127,0,-2,41,-36],[122,0,-3,38,-31],[106,0,-4,37,-30],[70,0,-5,34,-25],[38,0,-5,17,-12],[24,0,-5,14,-9],[15,0,-3,12,-8],[3,0,0,10,-6],[2,0,2,10,-7],[2,0,3,10,-7],[2,0,7,12,-7],[10,0,14,25,-16],[27,0,21,48,-32],[40,0,25,62,-43],[52,0,27,74,-52],[67,0,31,90,-66],[83,0,35,101,-80],[97,0,38,103,-89],[116,0,42,104,-96],[145,0,50,86,-103],[162,0,59,70,-99],[165,0,65,64,-96],[165,0,70,63,-93],[160,0,76,59,-86],[151,0,82,55,-77],[142,0,87,54,-70],[124,0,93,53,-58],[91,0,100,40,-39],[59,0,105,23,-26],[42,0,106,14,-19],[33,0,107,9,-15],[26,0,107,2,-11],[17,0,108,-3,-7],[9,0,107,-4,-7],[9,0,106,-4,-7],[11,0,105,-3,-7],[23,0,101,2,-9],[37,0,97,8,-13],[46,0,94,15,-16],[56,0,92,23,-20],[78,0,87,36,-30],[114,0,78,52,-44],[133,0,73,59,-52],[150,0,67,60,-61],[177,0,56,59,-79],[189,0,49,59,-87],[190,0,44,60,-88],[190,0,37,60,-90],[187,0,27,63,-91],[168,0,15,72,-89],[154,0,10,83,-87],[136,0,8,91,-84],[98,0,2,96,-75],[74,0,-1,92,-68],[61,0,-2,86,-63],[49,0,-3,79,-57],[31,0,-6,62,-44],[8,0,-9,34,-24],[-1,0,-10,13,-10],[-5,0,-10,0,-2],[-8,0,-11,-10,5],[-3,0,-11,-15,8],[1,0,-10,-17,9],[3,0,-10,-18,9],[12,0,-9,-18,11],[36,0,-6,-19,14],[51,0,-5,-18,14],[66,0,-2,-12,12],[99,0,4,6,0],[128,0,9,24,-17],[141,0,10,29,-23],[144,0,11,33,-27],[150,0,15,48,-44],[160,0,22,68,-78],[160,0,25,69,-100],[158,0,32,69,-116],[144,0,47,69,-140],[121,0,64,87,-146],[111,0,71,96,-146],[107,0,75,99,-145],[94,0,85,100,-142],[66,0,105,101,-120],[52,0,114,99,-109],[42,0,119,90,-104],[22,0,131,69,-84],[8,0,138,42,-59],[3,0,140,32,-50],[2,0,141,31,-49],[1,0,142,19,-39],[3,0,143,-20,-11],[15,0,142,-27,-6],[4,0,133,-32,8],[1,0,123,-36,20],[15,0,109,-32,27],[12,0,98,-30,35],[-1,0,89,-30,42],[-3,0,76,-21,42],[14,0,56,-1,24],[23,0,33,6,5],[16,0,18,3,1],[0,0,0,0,0]]},B3={step_ms:53,frames:[[0,0,0,0,0],[-1,0,-1,-1,5],[-2,0,-3,-4,16],[-3,0,-5,-6,27],[-4,0,-7,-9,39],[-6,0,-9,-12,53],[-8,0,-13,-15,69],[-11,0,-17,-18,87],[-13,0,-21,-21,105],[-15,0,-26,-23,122],[-17,0,-32,-25,137],[-19,0,-38,-27,152],[-20,0,-45,-27,163],[-20,0,-53,-27,171],[-21,0,-60,-26,178],[-21,0,-67,-25,180],[-21,0,-74,-24,178],[-20,0,-80,-22,175],[-20,0,-86,-20,171],[-19,0,-90,-19,163],[-19,0,-94,-17,155],[-17,0,-97,-15,147],[-16,0,-100,-14,137],[-15,0,-101,-12,131],[-15,0,-101,-12,124],[-14,0,-101,-12,120],[-14,0,-100,-12,118],[-14,0,-99,-12,120],[-15,0,-97,-13,126],[-16,0,-94,-15,137],[-18,0,-90,-17,151],[-20,0,-86,-20,167],[-22,0,-81,-22,186],[-24,0,-75,-24,204],[-26,0,-68,-26,222],[-28,0,-59,-27,237],[-29,0,-48,-28,249],[-29,0,-36,-28,257],[-29,0,-24,-29,257],[-29,0,-11,-29,258],[-29,0,1,-29,252],[-28,0,13,-29,242],[-26,0,23,-28,230],[-24,0,31,-27,214],[-22,0,39,-25,197],[-20,0,46,-23,178],[-19,0,52,-20,159],[-16,0,58,-17,139],[-13,0,63,-14,118],[-11,0,67,-11,98],[-8,0,71,-6,79],[-6,0,73,-2,58],[-4,0,75,2,38],[-2,0,75,6,20],[1,0,75,10,3],[3,0,75,12,-12],[4,0,74,15,-23],[4,0,72,17,-31],[4,0,70,16,-30],[4,0,67,15,-29],[4,0,63,13,-24],[3,0,57,11,-15],[1,0,50,6,-1],[-1,0,43,1,16],[-4,0,34,-5,35],[-6,0,25,-10,53],[-8,0,15,-13,69],[-10,0,4,-16,83],[-12,0,-6,-19,92],[-12,0,-17,-20,98],[-12,0,-27,-19,98],[-12,0,-36,-19,97],[-12,0,-44,-18,94],[-11,0,-50,-16,88],[-10,0,-55,-14,80],[-8,0,-59,-12,71],[-8,0,-62,-11,61],[-6,0,-64,-9,52],[-5,0,-65,-7,42],[-4,0,-65,-5,35],[-4,0,-65,-4,30],[-3,0,-63,-4,29],[-4,0,-61,-5,31],[-4,0,-58,-6,37],[-6,0,-55,-9,48],[-8,0,-52,-12,61],[-10,0,-49,-14,78],[-12,0,-45,-18,95],[-14,0,-42,-21,114],[-17,0,-39,-24,135],[-19,0,-36,-27,155],[-21,0,-31,-29,174],[-23,0,-26,-30,193],[-25,0,-19,-31,209],[-26,0,-11,-31,222],[-27,0,-3,-31,231],[-27,0,7,-30,233],[-27,0,16,-29,234],[-27,0,26,-28,234],[-26,0,34,-26,233],[-26,0,41,-25,227],[-25,0,48,-24,220],[-24,0,53,-22,214],[-23,0,58,-21,205],[-22,0,62,-20,196],[-21,0,65,-19,186],[-20,0,68,-17,177],[-19,0,72,-16,167],[-17,0,74,-14,158],[-17,0,76,-13,148],[-15,0,78,-12,140],[-15,0,80,-11,131],[-13,0,81,-10,122],[-12,0,82,-8,113],[-11,0,84,-6,103],[-10,0,85,-5,94],[-9,0,85,-4,86],[-8,0,85,-3,80],[-8,0,84,-2,76],[-8,0,83,-2,73],[-8,0,81,-2,73],[-8,0,79,-4,76],[-9,0,76,-5,82],[-10,0,72,-8,91],[-12,0,68,-11,103],[-13,0,63,-13,117],[-15,0,59,-16,132],[-17,0,54,-19,150],[-19,0,49,-22,169],[-22,0,44,-24,189],[-24,0,37,-26,208],[-26,0,29,-27,227],[-28,0,21,-28,243],[-29,0,11,-28,257],[-30,0,2,-28,267],[-31,0,-8,-27,273],[-31,0,-17,-27,276],[-31,0,-26,-27,275],[-31,0,-33,-27,271],[-30,0,-39,-27,264],[-29,0,-45,-28,256],[-28,0,-49,-28,245],[-27,0,-52,-28,233],[-26,0,-54,-28,220],[-24,0,-56,-28,209],[-24,0,-56,-28,199],[-22,0,-56,-27,188],[-21,0,-56,-27,178],[-20,0,-56,-26,169],[-19,0,-55,-25,160],[-19,0,-55,-25,152],[-17,0,-54,-24,146],[-17,0,-52,-24,141],[-17,0,-49,-24,143],[-18,0,-45,-25,147],[-19,0,-40,-27,156],[-20,0,-36,-28,169],[-22,0,-31,-30,182],[-24,0,-26,-31,197],[-25,0,-20,-31,211],[-26,0,-14,-31,220],[-27,0,-6,-31,228],[-27,0,2,-30,230],[-27,0,10,-30,230],[-26,0,18,-29,230],[-26,0,27,-28,230],[-26,0,34,-26,228],[-26,0,40,-25,224],[-24,0,46,-24,218],[-24,0,51,-23,209],[-22,0,55,-22,201],[-21,0,52,-21,187],[-16,0,48,-18,145],[-13,0,44,-13,109],[-10,0,40,-11,85],[-7,0,35,-7,61],[-5,0,29,-5,46],[-4,0,22,-3,32],[-2,0,15,-2,20],[-1,0,7,-1,8],[0,0,0,0,0]]},z3={step_ms:50,frames:[[0,0,0,0,0],[2,0,0,-4,1],[2,0,0,-8,2],[2,0,1,-12,5],[2,0,3,-16,8],[3,0,5,-21,12],[7,0,9,-26,17],[12,0,13,-31,21],[17,0,18,-35,26],[23,0,22,-40,31],[28,0,27,-44,36],[34,0,31,-48,40],[39,0,36,-52,44],[45,0,40,-55,48],[52,0,45,-58,50],[59,0,49,-60,52],[67,0,53,-61,53],[76,0,58,-61,51],[88,0,62,-60,48],[101,0,66,-57,42],[114,0,70,-51,35],[127,0,73,-45,27],[141,0,77,-38,19],[154,0,80,-30,10],[166,0,83,-22,2],[177,0,85,-15,-5],[184,0,86,-9,-10],[188,0,85,-4,-14],[190,0,84,0,-16],[191,0,82,1,-15],[190,0,80,-1,-12],[187,0,77,-5,-8],[183,0,75,-11,-3],[178,0,72,-20,3],[171,0,68,-29,9],[162,0,65,-38,16],[152,0,62,-47,21],[140,0,58,-55,27],[128,0,55,-62,31],[116,0,52,-67,33],[104,0,49,-68,34],[92,0,47,-68,34],[82,0,45,-69,34],[72,0,44,-69,33],[63,0,43,-69,32],[55,0,43,-69,31],[47,0,42,-69,30],[39,0,42,-69,29],[32,0,42,-69,27],[27,0,42,-69,26],[24,0,42,-69,24],[25,0,42,-69,22],[28,0,42,-69,20],[31,0,42,-69,18],[35,0,42,-69,16],[38,0,41,-69,14],[41,0,41,-67,12],[43,0,40,-65,10],[45,0,39,-62,8],[45,0,37,-58,5],[44,0,35,-53,3],[43,0,32,-49,1],[41,0,30,-44,-1],[40,0,28,-38,-2],[38,0,25,-33,-4],[36,0,23,-27,-6],[33,0,20,-22,-7],[31,0,18,-17,-9],[28,0,16,-12,-10],[24,0,13,-8,-11],[20,0,11,-4,-12],[12,0,9,-1,-12],[4,0,7,1,-13],[-6,0,5,3,-13],[-16,0,4,3,-12],[-26,0,2,3,-11],[-35,0,1,1,-8],[-44,0,0,-3,-4],[-53,0,-1,-7,0],[-60,0,-1,-12,4],[-66,0,-1,-17,9],[-70,0,0,-23,15],[-72,0,1,-29,20],[-71,0,4,-35,26],[-68,0,7,-41,31],[-62,0,11,-46,36],[-56,0,14,-51,41],[-47,0,19,-55,45],[-35,0,23,-58,48],[-21,0,27,-60,51],[-6,0,31,-61,53],[10,0,36,-60,53],[26,0,40,-57,53],[42,0,45,-53,52],[58,0,49,-47,51],[74,0,53,-41,49],[90,0,57,-34,47],[105,0,61,-26,45],[120,0,65,-19,42],[133,0,69,-13,40],[146,0,72,-7,37],[157,0,75,-3,34],[167,0,78,0,31],[174,0,81,1,29],[178,0,83,0,27],[181,0,84,-2,25],[180,0,85,-5,23],[178,0,85,-10,21],[172,0,84,-15,21],[163,0,82,-21,20],[151,0,79,-28,21],[139,0,75,-34,23],[126,0,72,-41,27],[113,0,69,-47,31],[100,0,65,-53,35],[87,0,61,-58,40],[74,0,58,-63,45],[61,0,54,-66,50],[49,0,50,-69,54],[40,0,48,-69,57],[33,0,46,-69,59],[28,0,45,-69,60],[27,0,43,-69,60],[27,0,43,-69,59],[30,0,42,-69,59],[33,0,42,-69,58],[37,0,42,-68,57],[41,0,42,-67,56],[45,0,42,-64,55],[49,0,42,-60,53],[53,0,42,-55,52],[57,0,42,-50,50],[60,0,42,-43,48],[62,0,42,-36,46],[62,0,41,-29,45],[62,0,40,-22,43],[59,0,39,-15,40],[54,0,37,-9,38],[48,0,35,-3,36],[41,0,33,1,34],[34,0,31,5,32],[27,0,29,7,30],[19,0,26,8,27],[12,0,24,8,25],[4,0,22,5,23],[-4,0,19,2,21],[-12,0,17,-2,19],[-19,0,15,-7,17],[-27,0,13,-13,16],[-34,0,10,-19,14],[-41,0,8,-25,12],[-48,0,6,-32,11],[-54,0,5,-38,10],[-60,0,3,-44,9],[-65,0,2,-50,8],[-69,0,0,-55,7],[-73,0,-1,-59,6],[-76,0,-1,-63,6],[-77,0,-1,-65,6],[-76,0,-1,-66,7],[-73,0,1,-65,9],[-67,0,3,-62,13],[-60,0,6,-59,18],[-51,0,9,-54,24],[-42,0,13,-49,31],[-31,0,17,-43,38],[-20,0,21,-37,45],[-8,0,25,-30,52],[5,0,29,-23,60],[17,0,34,-17,66],[30,0,38,-11,72],[28,0,35,-5,71],[26,0,31,-1,69],[24,0,28,3,66],[21,0,24,6,60],[19,0,21,7,54],[16,0,17,7,45],[13,0,13,6,35],[9,0,9,5,24],[5,0,5,3,12],[0,0,0,0,0]]},G3={nod:x3,headshake:y3,greeting:S3,laugh:M3,shy:w3,stretching:T3,idle:E3,acknowledge:A3,curious:R3,happy:C3,caring:P3,surprised:L3,confused:D3,sleepy:N3,excited:I3,scanning:F3,dance_chill:U3,dance_groove:O3,dance_hype:k3,dance_waltz:B3,dance_jazz:z3},H3=i=>(i.frames.length-1)/i.fps,V3=Object.fromEntries(Object.entries(G3).map(([i,e])=>[i,{hz:1e3/e.step_ms,step_ms:e.step_ms,frames:e.frames.map($0)}]));[...Object.keys(V3)];const W3={chirp:{tones:[{at:0,lasts:.09,from:900,to:1350,wave:"triangle"},{at:.08,lasts:.07,from:1350,to:1150,wave:"triangle",loud:.6}]},"chirp-up":{tones:[{at:0,lasts:.1,from:640,to:960,wave:"triangle"},{at:.12,lasts:.15,from:880,to:1500,wave:"triangle"}]},"chirp-down":{tones:[{at:0,lasts:.12,from:1250,to:820,wave:"triangle"},{at:.14,lasts:.18,from:900,to:500,wave:"triangle"}]},hmm:{tones:[{at:0,lasts:.55,from:215,to:232,via:262,wave:"sine",loud:1.3,wobble:5}]},giggle:{tones:[0,1,2,3,4].map(i=>({at:i*.085,lasts:.06,from:[1180,940,1240,980,1080][i],to:[1320,1040,1380,1060,900][i],wave:"triangle",loud:.8}))},gasp:{hiss:[{at:0,lasts:.2,from:700,to:3200,loud:.9}],tones:[{at:.04,lasts:.14,from:980,to:1750,wave:"sine",loud:.7}]},sigh:{hiss:[{at:0,lasts:.7,from:1900,to:480,loud:.8,sharp:.7}],tones:[{at:.02,lasts:.6,from:520,to:320,wave:"sine",loud:.45}]},purr:{purr:{at:0,lasts:.85}},beeps:{tones:[{at:0,lasts:.085,from:1040,to:1040,wave:"sine"},{at:.17,lasts:.085,from:1040,to:1040,wave:"sine"}]},whee:{tones:[{at:0,lasts:.62,from:520,to:1120,via:1560,wave:"sine",wobble:9}]},yawn:{tones:[{at:0,lasts:.95,from:300,to:235,via:540,wave:"sine",loud:1.1}],hiss:[{at:.3,lasts:.6,from:900,to:400,loud:.35,sharp:.6}]},"uh-oh":{tones:[{at:0,lasts:.15,from:660,to:650,wave:"triangle"},{at:.21,lasts:.24,from:470,to:430,wave:"triangle"}]}},q3=.16;class X3{audio=null;out=null;noise=null;on=!0;constructor(){typeof window>"u"||(window.addEventListener("pointerdown",this.unlock,!0),window.addEventListener("keydown",this.unlock,!0))}unlock=()=>{if(this.on)try{if(!this.audio){const e=window.AudioContext||window.webkitAudioContext;if(!e)return;this.audio=new e,this.out=this.audio.createGain(),this.out.gain.value=q3,this.out.connect(this.audio.destination)}this.audio.state==="suspended"&&this.audio.resume()}catch{}};setOn(e){this.on=e}play(e){const t=this.audio,n=this.out,s=W3[e];if(!this.on||!t||!n||!s||t.state==="closed")return;const r=t.currentTime+.01;for(const a of s.tones||[]){const o=t.createOscillator(),l=t.createGain(),c=r+a.at,h=c+a.lasts,u=a.loud??1;if(o.type=a.wave||"sine",o.frequency.setValueAtTime(a.from,c),a.via?(o.frequency.exponentialRampToValueAtTime(a.via,c+a.lasts*.45),o.frequency.exponentialRampToValueAtTime(a.to,h)):o.frequency.exponentialRampToValueAtTime(Math.max(1,a.to),h),a.wobble){const d=t.createOscillator(),f=t.createGain();d.frequency.value=a.wobble,f.gain.value=a.from*.025,d.connect(f).connect(o.frequency),d.start(c),d.stop(h+.05)}l.gain.setValueAtTime(1e-4,c),l.gain.exponentialRampToValueAtTime(u,c+Math.min(.012,a.lasts*.25)),l.gain.setValueAtTime(u,c+a.lasts*.55),l.gain.exponentialRampToValueAtTime(1e-4,h+.04),o.connect(l).connect(n),o.start(c),o.stop(h+.06)}for(const a of s.hiss||[]){const o=t.createBufferSource(),l=t.createBiquadFilter(),c=t.createGain(),h=r+a.at,u=h+a.lasts,d=(a.loud??1)*.7;o.buffer=this.breath(t),l.type="bandpass",l.Q.value=1.4*(a.sharp??1),l.frequency.setValueAtTime(a.from,h),l.frequency.exponentialRampToValueAtTime(a.to,u),c.gain.setValueAtTime(1e-4,h),c.gain.exponentialRampToValueAtTime(d,h+a.lasts*.25),c.gain.exponentialRampToValueAtTime(1e-4,u),o.connect(l).connect(c).connect(n),o.start(h),o.stop(u+.02)}if(s.purr){const a=t.createOscillator(),o=t.createBiquadFilter(),l=t.createGain(),c=t.createOscillator(),h=t.createGain(),u=r+s.purr.at,d=u+s.purr.lasts;a.type="sawtooth",a.frequency.setValueAtTime(74,u),a.frequency.linearRampToValueAtTime(66,d),o.type="lowpass",o.frequency.value=420,c.frequency.value=23,h.gain.value=.45,l.gain.setValueAtTime(1e-4,u),l.gain.exponentialRampToValueAtTime(.5,u+.12),l.gain.setValueAtTime(.5,d-.2),l.gain.exponentialRampToValueAtTime(1e-4,d),c.connect(h).connect(l.gain),a.connect(o).connect(l).connect(n),a.start(u),c.start(u),a.stop(d+.02),c.stop(d+.02)}}breath(e){if(!this.noise){this.noise=e.createBuffer(1,e.sampleRate,e.sampleRate);const t=this.noise.getChannelData(0);let n=22222;for(let s=0;s<t.length;s+=1)n=n*16807%2147483647,t[s]=n/2147483647*2-1}return this.noise}dispose(){typeof window<"u"&&(window.removeEventListener("pointerdown",this.unlock,!0),window.removeEventListener("keydown",this.unlock,!0)),this.audio?.close().catch(()=>{}),this.audio=null,this.out=null}}const j3={two:{eye:[-.35,.75,1.9],target:[.05,.25,.2]},visit:{eye:[.2,.6,1.5],target:[-.35,.45,-.6]},wide:{eye:[.4,1.15,3.4],target:[-.1,.35,-.4]}},K3=20,Xo={pitch:{bone:"wrist_pitch",axis:[-1,0,0],from:K3},roll:{bone:"wrist_roll",axis:[0,0,1],from:0},yaw:{bone:"base_yaw",axis:[0,-1,0],from:0},shoulder:{bone:"base_pitch",axis:[1,0,0],from:0},elbow:{bone:"elbow_pitch",axis:[-1,0,0],from:0}},Lp=Math.PI/180,Fi={wide:1.56,deep:.76,thick:.034,high:.73},Ui=new D(-.42,0,-.1),jo=.36,$3=-.76/2-.012,Dp=32,oa={round:.44,down:1.3},Y3=.3,J3=.25,Z3=.045,Q3=250,Np=1.5,Ip=i=>i*i*(3-2*i),la=(i,e,t,n)=>i+(e-i)*(1-Math.exp(-t/n));class eT{canvas;events;renderer;scene=new gv;camera=new Tn(Dp,1,.05,30);controls;sounds=new X3;watch=null;raf=0;last=0;idleSkips=0;clock=0;gone=!1;broken=!1;still=!1;wide=1;high=1;bones={};rest={};goal=[...Bi];pose=[...Bi];playing=null;breath=1;turn=new Qn;axis=new D;ring=new Float32Array(nn*3);resting=new Float32Array(nn*3);moving=new Float32Array(nn*3);scratch=new Float32Array(nn*3);leds=Array.from({length:nn},()=>new D);face=null;spot=null;bounce=null;halo=null;lit=[];spill=[];mean=new Be;seen=new D;out=new D;room={left:0,right:0,top:0,bottom:0};look=new D(Ui.x+.2,.165,0);fit=1.3;shift=new re;framed=!1;constructor(e,t={}){this.canvas=e,this.events=t,this.renderer=new KM({canvas:e,antialias:!0,alpha:!1,powerPreference:"high-performance",...t.view?.hdr?{outputBufferType:$t}:{}}),this.renderer.setPixelRatio(Math.min(window.devicePixelRatio||1,2)),this.renderer.shadowMap.enabled=!0,this.renderer.shadowMap.type=Ma,this.renderer.toneMapping=Ua,this.renderer.toneMappingExposure=1.12,this.scene.background=new Be("#080b16"),this.scene.fog=new Xu("#080b16",.2),this.controls=new t3(this.camera,e),this.controls.enablePan=!1,this.controls.enableDamping=!0,this.controls.dampingFactor=.09,this.controls.rotateSpeed=.6,this.controls.zoomSpeed=.7,this.controls.minPolarAngle=.72,this.controls.maxPolarAngle=1.46,this.controls.minAzimuthAngle=oa.round-1.05,this.controls.maxAzimuthAngle=oa.round+.8,this.still=typeof window.matchMedia=="function"&&window.matchMedia("(prefers-reduced-motion: reduce)").matches,this.controls.addEventListener("start",()=>{this.transition=void 0}),t.view&&(this.camera.far=40),t.view?t.view.furnish(this.scene,this.renderer,this.camera,Fp(),{base:Ui.clone(),forward:Math.PI/2-jo,width:.18,foot:.0035}):this.furnish(),this.contact(),this.size(),this.reframe(),typeof ResizeObserver<"u"&&(this.watch=new ResizeObserver(()=>this.size()),this.watch.observe(e)),window.addEventListener("resize",this.size),document.addEventListener("visibilitychange",this.shown),Pl(fu,0,this.ring),this.draw()}async load(e="/lamp.glb",t=new V0){if(!this.face)try{let n;for(let s=1;!n;s+=1)try{n=await t.loadAsync(e)}catch(r){if(s===5||this.gone)throw r;await new Promise(a=>setTimeout(a,1e3))}if(this.gone||this.face||(this.stand(n.scene),this.events.onModel?.(n.scene,this.camera),await this.renderer.compileAsync(this.scene,this.camera).catch(()=>{}),this.gone))return;this.reframe(!0),this.draw(),this.shown()}catch(n){this.broken=!0,this.end("stopped"),this.playing=null;const s=n instanceof Error?n.message:String(n);throw this.events.onError?.(`The lamp could not be loaded: ${s}`),n}}play(e,t){return this.held=!1,this.end("stopped"),this.gone||this.broken?Promise.resolve("stopped"):new Promise(n=>{const s=e.frames[0]||Bi;this.playing={motion:e,id:t,phase:"in",t:0,from:[...this.goal],took:this.reach(this.goal,s,.22,110),cue:0,lit:0,settled:!1,settle:n},this.events.onPlaying?.(t)})}stop(){this.held=!1;const e=this.playing;!e||e.settled||(this.end("stopped"),this.playing={...e,phase:"out",t:0,from:[...this.goal],took:this.reach(this.goal,Bi,.35,80),settled:!0},this.events.onPlaying?.(null))}held=!1;simulated=!1;shotName="hero";transition;hold(e,t){if(t.length!==this.ring.length)throw new RangeError("Expected RGB for every LED");this.playing&&(this.end("stopped"),this.playing=null,this.events.onPlaying?.(null)),this.held=!0,this.goal=[...e],this.ring.set(t)}drawn(){return[...this.pose]}setPlace(e){this.events.view?.select(e)}shot(e){this.shotName=e;const t=this.events.view?.framing.front;this.controls.maxAzimuthAngle=t?Math.PI/2-jo+.85:oa.round+.8,this.transition={time:performance.now(),eye:this.camera.position.clone(),target:this.controls.target.clone()}}setRoom(e){this.room={left:Math.max(0,e.left||0),right:Math.max(0,e.right||0),top:Math.max(0,e.top||0),bottom:Math.max(0,e.bottom||0)},!this.raf&&!this.gone&&(this.reframe(!0),this.draw())}setSound(e){this.sounds.setOn(e)}dispose(){this.gone=!0,this.end("stopped"),cancelAnimationFrame(this.raf),this.watch?.disconnect(),window.removeEventListener("resize",this.size),document.removeEventListener("visibilitychange",this.shown),this.controls.dispose(),this.sounds.dispose(),this.scene.traverse(e=>{const t=e;t.geometry?.dispose?.();for(const n of[].concat(t.material||[])){for(const s of Object.values(n))s&&s.isTexture&&s.dispose();n.dispose()}}),this.spot?.shadow.map?.dispose(),this.events.view?.dispose(),this.renderer.dispose()}end(e){const t=this.playing;!t||t.settled||(t.settled=!0,t.settle(e))}reach(e,t,n,s){const r=Math.max(...e.map((a,o)=>Math.abs(t[o]-a)));return r<.3?0:Math.max(n,r/s)}step(e){this.clock+=e;const t=Bi.map(c=>c);if(!this.still){const c=Math.sin(this.clock/4.6*Math.PI*2),h=Math.sin(this.clock/4.6*Math.PI*2-.9);t[3]+=-.5*c*this.breath,t[4]+=.9*c*this.breath,t[0]+=.7*h*this.breath}Pl(fu,this.clock,this.resting);const n=this.playing;if(!n){this.breath=Math.min(1,this.breath+e/1.2),this.goal=t,this.ring.set(this.resting);return}this.breath=0;const{motion:s}=n,r=H3(s),a=s.frames[0]||Bi,o=s.frames[s.frames.length-1]||Bi;n.t+=e;let l=0;if(n.phase==="in"){const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,u)=>h+(a[u]-h)*Ip(c)),n.lit=Math.min(1,n.lit+e/.25),c>=1&&(n.phase="run",n.t=0)}else if(n.phase==="run"){const c=Math.min(s.frames.length-1,n.t*s.fps),h=Math.min(s.frames.length-2,Math.floor(c)),u=s.frames[Math.max(0,h)],d=s.frames[Math.min(s.frames.length-1,h+1)];for(this.goal=u.map((f,m)=>f+(d[m]-f)*(c-h)),n.lit=Math.min(1,n.lit+e/.25),l=n.t;n.cue<s.sounds.length&&s.sounds[n.cue].t<=n.t;)this.sounds.play(s.sounds[n.cue].sound),n.cue+=1;n.t>=r&&(n.phase="out",n.t=0,n.from=[...o],n.took=this.reach(o,Bi,.35,80))}else{const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,u)=>h+(t[u]-h)*Ip(c)),n.lit=Math.max(0,n.lit-e/.5),l=r+n.t,c>=1&&n.lit<=0&&(this.playing=null,n.settled||(n.settled=!0,n.settle("done"),this.events.onPlaying?.(null)))}_3(s.light,l,this.moving,this.scratch);for(let c=0;c<this.ring.length;c+=1)this.ring[c]=this.resting[c]+(this.moving[c]-this.resting[c])*n.lit}move(e){const t=this.simulated&&!this.still&&this.held&&this.goal.every(r=>Math.abs(r)<.01)?Math.sin(performance.now()*.00125):0,n=Q3*e,s=1-Math.exp(-e/Z3);Ds.forEach((r,a)=>{const o=r==="elbow"?.7:r==="shoulder"?-.42:r==="pitch"?.5:0,l=(this.goal[a]+t*o-this.pose[a])*s;this.pose[a]+=Math.max(-n,Math.min(n,l));const c=this.bones[r],h=this.rest[r];!c||!h||(this.axis.fromArray(Xo[r].axis),c.quaternion.copy(h).multiply(this.turn.setFromAxisAngle(this.axis,(this.pose[a]+Xo[r].from)*Lp)))})}shine(){let e=0,t=0,n=0,s=0;for(let a=0;a<nn;a+=1){const o=this.ring[a*3]**2.2,l=this.ring[a*3+1]**2.2,c=this.ring[a*3+2]**2.2;this.leds[a].set(o,l,c),e+=o,t+=l,n+=c,s+=Math.max(o,l,c)}s/=nn;const r=Math.max(e,t,n,1e-6);if(this.mean.setRGB(e/r,t/r,n/r),this.spot&&(this.spot.color.copy(this.mean),this.spot.intensity=Np*s),this.bounce&&(this.bounce.color.copy(this.mean),this.bounce.intensity=Np*.11*s),this.lit.forEach((a,o)=>{a.emissive.copy(this.mean),a.emissiveIntensity=this.spill[o]*s}),this.halo&&this.face){this.face.getWorldPosition(this.seen),this.out.set(0,1,0).transformDirection(this.face.matrixWorld);const a=Math.max(0,this.out.dot(this.seen.sub(this.camera.position).normalize().negate()));this.halo.material.color.copy(this.mean),this.halo.material.opacity=Math.min(1,.5*s*a**1.5)}}size=()=>{const e=Math.max(1,this.canvas.clientWidth),t=Math.max(1,this.canvas.clientHeight),n=Math.min(window.devicePixelRatio||1,this.events.view?.pixelRatio??2);e===this.wide&&t===this.high&&this.renderer.getPixelRatio()===n||(this.wide=e,this.high=t,this.renderer.setPixelRatio(n),this.renderer.setSize(e,t,!1),this.camera.aspect=e/t,this.camera.updateProjectionMatrix(),this.raf||(this.reframe(!0),this.draw()))};reframe(e=!1,t=0){const n={wide:Math.max(160,this.wide-this.room.left-this.room.right),high:Math.max(160,this.high-this.room.top-this.room.bottom)},s=Math.tan(Dp*Lp/2),r=Math.atan(s*n.high/this.high),a=Math.atan(s*n.wide/this.high),o=this.events.view?.framing,l=Math.max((o?.height??Y3)/Math.sin(r),(o?.width??J3)/Math.sin(a)),c=Math.min(1,Math.max(0,(n.wide/n.high-.7)/.9)),h=o?.front,u=h?Math.PI/2-jo:oa.round,d=h?Math.PI/2-.17:oa.down-.3*(1-c),f=h?Ui.x:Ui.x+.03+(o?.offset??.2)*c,m=(this.room.right-this.room.left)/2,b=(this.room.bottom-this.room.top)/2+(this.shotName==="visit"?n.high*.065:0),g=e||!this.framed||!!this.events.view&&this.still,p=this.fit;this.fit=g?l:la(this.fit,l,t,.16),this.shift.set(g?m:la(this.shift.x,m,t,.16),g?b:la(this.shift.y,b,t,.16)),o&&(this.look.y=o.centerY),this.look.z=h?Ui.z:0,this.look.x=g?f:la(this.look.x,f,t,.16);const x=this.shotName==="hero"?null:j3[this.shotName],y=x?Math.min(1,n.wide/(1.45*this.high),n.high/this.high):1,v=g||this.still?y:la(this.camera.zoom,y,t,.16);Math.abs(v-this.camera.zoom)>1e-5&&(this.camera.zoom=v,this.camera.updateProjectionMatrix());const M=this.transition;if(x||M){if(this.controls.minDistance=.2,this.controls.maxDistance=Math.max(6,this.fit*1.9),M){const w=x?new D(...x.target):this.look,_=x?new D(...x.eye):new D().setFromSphericalCoords(this.fit,d,u).add(w),S=this.still?1:Math.min(1,(performance.now()-M.time)/900),L=S*S*(3-2*S);this.camera.position.lerpVectors(M.eye,_,L),this.controls.target.lerpVectors(M.target,w,L),S===1&&(this.transition=void 0)}}else this.controls.target.copy(this.look),this.controls.minDistance=this.fit*.5,this.controls.maxDistance=this.fit*1.9,this.framed?Math.abs(this.fit-p)>1e-6&&this.camera.position.sub(this.controls.target).multiplyScalar(this.fit/p).add(this.controls.target):(this.camera.position.setFromSphericalCoords(this.fit,d,u).add(this.look),this.framed=!0);Math.abs(this.shift.x)>.25||Math.abs(this.shift.y)>.25?this.camera.setViewOffset(this.wide,this.high,this.shift.x,this.shift.y,this.wide,this.high):this.camera.view?.enabled&&this.camera.clearViewOffset()}shown=()=>{cancelAnimationFrame(this.raf),this.raf=0,this.idleSkips=0,!(document.hidden||this.gone)&&(this.last=performance.now(),this.raf=requestAnimationFrame(this.tick))};tick=e=>{if(this.gone)return;if(this.raf=requestAnimationFrame(this.tick),this.events.view&&(this.renderer.getPixelRatio()!==Math.min(window.devicePixelRatio||1,this.events.view.pixelRatio)&&this.size(),(!this.held||this.pose.every((s,r)=>Math.abs(s-this.goal[r])<.01))&&!this.playing&&!this.transition&&e-this.last<32)){this.idleSkips++;return}const t=Math.min(.25,Math.max(0,(e-this.last)/1e3));this.last=e,this.held||this.step(t),this.move(t),this.reframe(!1,t),this.draw()};draw(){this.controls.update(),this.shine(),this.events.view?this.events.view.render(this.renderer,this.scene,this.camera,this.idleSkips):this.renderer.render(this.scene,this.camera),this.idleSkips=0}furnish(){const e=new dn({map:Fp(),color:"#8a6a52",roughness:.62,metalness:0}),t=new ht(new oi(Fi.wide,Fi.thick,Fi.deep),e);t.position.set(0,-.034/2,0),t.receiveShadow=!0,this.scene.add(t);const n=new dn({color:"#1b2036",roughness:.8});for(const p of[-1,1]){const x=new ht(new oi(.04,Fi.high-Fi.thick,Fi.deep-.1),n);x.position.set(p*(Fi.wide/2-.06),-.034-(Fi.high-Fi.thick)/2,0),x.receiveShadow=!0,this.scene.add(x)}const s=new ht(new Jn(9,4.4),new dn({color:"#2b3668",roughness:.96,emissive:"#0d1326",emissiveIntensity:1}));s.position.set(0,1.2,$3),s.receiveShadow=!0,this.scene.add(s);const r=new ht(new Jn(9,6),new dn({color:"#0d1122",roughness:.9}));r.rotation.x=-Math.PI/2,r.position.set(0,-.73,1.6),r.receiveShadow=!0,this.scene.add(r);const a=new Kn,o=new ht(new oi(.2,.014,.145),new dn({color:"#27408f",roughness:.55})),l=new ht(new oi(.194,.01,.141),new dn({color:"#e9e4d8",roughness:.9}));o.position.y=.007,l.position.set(.002,.0072,.003),a.add(o,l),a.position.set(.05,0,.1),a.rotation.y=-.22;const c=new dn({color:"#ded8cc",roughness:.42,side:Un}),h=new Kn,u=new ht(new Vl(.04,.035,.088,40,1,!0),c),d=new ht(new ja(.035,40),c),f=new ht(new ja(.038,40),new dn({color:"#2a1a12",roughness:.25})),m=new ht(new ed(.024,.006,12,28,Math.PI),c);u.position.y=.044,d.rotation.x=Math.PI/2,d.position.y=5e-4,f.rotation.x=-Math.PI/2,f.position.y=.07,m.rotation.z=-Math.PI/2,m.position.set(.04,.046,0),h.add(u,d,f,m),h.position.set(.47,0,-.14),h.rotation.y=.5;for(const p of[a,h])p.traverse(x=>{x.castShadow=!0,x.receiveShadow=!0}),this.scene.add(p);this.scene.add(new A0("#b4bde0","#14121c",.5));const b=new au("#c3ccff",.55);b.position.set(-1.6,2.2,.5),this.scene.add(b);const g=new au("#d9dcee",.24);g.position.set(.9,.8,2),this.scene.add(g)}contact(){const e=new ht(new Jn(.3,.3),new $n({map:Up(),color:"#000000",transparent:!0,opacity:.62,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}));e.rotation.x=-Math.PI/2,e.position.set(Ui.x,8e-4,Ui.z),e.renderOrder=1,this.scene.add(e)}stand(e){for(const x of Ds){const y=e.getObjectByName(Xo[x].bone);if(!y)throw new Error(`the model has no bone called ${Xo[x].bone}`);this.bones[x]=y,this.rest[x]=y.quaternion.clone()}e.traverse(x=>{const y=x;y.isMesh&&(y.castShadow=!0,y.receiveShadow=!0,y.frustumCulled=!1)}),this.events.view&&e.traverse(x=>{if(!(x instanceof ht))return;const y=x.material;if(y instanceof dn){const v=Math.max(y.color.r,y.color.g,y.color.b);y.roughness=v>.6?.42:v<.05?.6:.38,y.metalness=0}}),e.updateMatrixWorld(!0);const t=this.bones.roll,n=[],s=new D;e.traverse(x=>{const y=x;if(!y.isMesh||!nT(y,"5_wrist_pitch"))return;const v=y.material;if(v.name==="Level 6"){const M=y.geometry.getAttribute("position");for(let _=0;_<M.count;_+=1)y.getVertexPosition(_,s),t.worldToLocal(y.localToWorld(s)),n.push(s.x,s.y,s.z);const w=v.clone();y.material=w,this.lit.push(w),this.spill.push(.06)}else if(v.name==="Level 1"){const M=v.clone();y.material=M,this.lit.push(M),this.spill.push(.06)}});const r=tT(n)||{middle:new D(0,.068,0),out:new D(0,1,0),front:.004,across:.083},a=r.across,o=new Ct;o.position.copy(r.middle).addScaledVector(r.out,r.front),o.quaternion.setFromUnitVectors(new D(0,1,0),r.out),t.add(o),this.face=o,e.updateMatrixWorld(!0);const l=new D(0,1,0).transformDirection(o.matrixWorld);e.rotation.y=Math.atan2(l.z,l.x)-jo,e.updateMatrixWorld(!0);const c=e.getObjectByName("0_base")||e,h=new Bn().setFromObject(c),u=h.getCenter(new D);e.position.set(Ui.x-u.x,-h.min.y,Ui.z-u.z),e.updateMatrixWorld(!0),this.scene.add(e);const d=new kt({uniforms:{leds:{value:this.leds},across:{value:a}},vertexShader:"varying vec2 at; void main() { at = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",fragmentShader:`
        uniform vec3 leds[${nn}];
        uniform float across;
        varying vec2 at;
        void main() {
          float r = length(at) / across;
          float round = (atan(at.x, at.y) / 6.28318530718 + 1.0) * ${nn}.0;
          int a = int(mod(floor(round), ${nn}.0));
          int b = int(mod(floor(round) + 1.0, ${nn}.0));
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
        }`,transparent:!0,premultipliedAlpha:!0,depthWrite:!1,side:Un,toneMapped:!1}),f=new ht(new Wl(a*.14,a,96,1),d);f.rotation.x=-Math.PI/2,f.position.y=.0012,f.renderOrder=2,o.add(f);const m=new id("#ffffff",0,4.5,1.02,.85,2);m.position.set(0,.014,0);const b=new Ct;b.position.set(0,1,0),o.add(m,b),m.target=b,m.castShadow=!0,m.shadow.mapSize.setScalar(2048),m.shadow.camera.near=.03,m.shadow.camera.far=4.5,m.shadow.bias=-6e-4,m.shadow.normalBias=.004,m.shadow.radius=3.5,this.spot=m;const g=new C0("#ffffff",0,3,2);g.position.set(0,.3,0),o.add(g),this.bounce=g;const p=new Ev(new s0({map:Up(),color:"#ffffff",transparent:!0,opacity:0,blending:Ia,depthWrite:!1}));p.scale.setScalar(.46),p.position.set(0,.012,0),p.renderOrder=3,o.add(p),this.halo=p,this.move(0),e.updateMatrixWorld(!0)}}function tT(i){const e=i.length/3;if(e<12)return null;const t=new D;for(let f=0;f<i.length;f+=3)t.x+=i[f],t.y+=i[f+1],t.z+=i[f+2];t.divideScalar(e);const n=[[0,0,0],[0,0,0],[0,0,0]];for(let f=0;f<i.length;f+=3){const m=[i[f]-t.x,i[f+1]-t.y,i[f+2]-t.z];for(let b=0;b<3;b+=1)for(let g=0;g<3;g+=1)n[b][g]+=m[b]*m[g]}const s=(f,m)=>f.map(b=>b[0]*m[0]+b[1]*m[1]+b[2]*m[2]),r=(f,m)=>{let b=m;for(let g=0;g<80;g+=1){const p=s(f,b),x=Math.hypot(p[0],p[1],p[2])||1;b=p.map(y=>y/x)}return b},a=r(n,[.31,.57,.76]),o=s(n,a).reduce((f,m,b)=>f+m*a[b],0),l=r(n.map((f,m)=>f.map((b,g)=>b-o*a[m]*a[g])),[.73,-.21,.65]),c=new D().fromArray(a).cross(new D().fromArray(l)).normalize();if(!(c.lengthSq()>.5))return null;c.dot(t)<0&&c.negate();let h=0,u=0;const d=new D;for(let f=0;f<i.length;f+=3){d.set(i[f],i[f+1],i[f+2]).sub(t);const m=d.dot(c);h=Math.max(h,m),u=Math.max(u,d.addScaledVector(c,-m).length())}return u>.02?{middle:t,out:c,front:h,across:u}:null}function nT(i,e){for(let t=i;t;t=t.parent)if(t.name===e)return!0;return!1}function Fp(){const i=document.createElement("canvas");i.width=1024,i.height=512;const e=i.getContext("2d");if(e){e.fillStyle="#c9a88a",e.fillRect(0,0,i.width,i.height);let n=91;const s=()=>(n=n*16807%2147483647,n/2147483647);for(let r=0;r<520;r+=1){const a=s()*i.height,o=.6+s()*2.6,l=s();e.fillStyle=l>.5?`rgba(255, 236, 214, ${.03+s()*.07})`:`rgba(74, 44, 24, ${.03+s()*.09})`,e.fillRect(0,a,i.width,o)}for(let r=0;r<26;r+=1){e.strokeStyle=`rgba(66, 38, 20, ${.06+s()*.08})`,e.lineWidth=.8+s()*1.4;const a=s()*i.height,o=(s()-.5)*18;e.beginPath(),e.moveTo(0,a),e.bezierCurveTo(i.width*.3,a+o,i.width*.7,a-o,i.width,a+o*.4),e.stroke()}}const t=new fs(i);return t.colorSpace=Ot,t.anisotropy=8,t}function Up(){const i=document.createElement("canvas");i.width=128,i.height=128;const e=i.getContext("2d");if(e){const n=e.createRadialGradient(64,64,0,64,64,64);n.addColorStop(0,"rgba(255, 255, 255, 0.9)"),n.addColorStop(.22,"rgba(255, 255, 255, 0.42)"),n.addColorStop(.55,"rgba(255, 255, 255, 0.1)"),n.addColorStop(1,"rgba(255, 255, 255, 0)"),e.fillStyle=n,e.fillRect(0,0,128,128)}const t=new fs(i);return t.colorSpace=Ot,t}const J0={pitch:"head_pitch",roll:"head_roll",yaw:"base_yaw",shoulder:"shoulder",elbow:"elbow"},iT=4096/(2*Math.PI),sT=2048,Op={yellow:[1,.8,0],red:[1,0,0],green:[0,1,.12],blue:[0,.22,1],cyan:[0,.9,1],purple:[.62,0,1],orange:[1,.34,0],pink:[1,.22,.42],white:[1,.88,.72],warm:[1,.55,0]},$c=5;function rT(i,e=Y0){const t=Array.isArray(i.name)?i.name:[],n=Array.isArray(i.position)?i.position:[],s=Ds.map(a=>{const o=t.indexOf(J0[a]),l=o>=0?n[o]:void 0;return typeof l=="number"&&Number.isFinite(l)?sT+l*iT:null});return $0(s.map((a,o)=>a===null?0:a-e[o])).map((a,o)=>s[o]===null?null:a)}function kp(i,e,t){const n=t??Op[String(i.colour)]??Op.warm,s=Math.min($c,Math.max(1,Number(i.level)||$c)),r=i.on===!1?0:.25+.75*(s-1)/($c-1),a=n.map(o=>(o*r)**(1/2.2));for(let o=0;o<nn;o+=1)e.set(a,o*3)}class aT{stage;office;joined=!1;asked=[...Bi];ring=new Float32Array(nn*3);currentLight={on:!0,colour:"warm",level:3};accent;stand=[...Y0];heard=0;constructor(e,t,n){this.office=new Qw(e),this.stage=new eT(e,{onError:t,view:this.office,onModel:n}),this.stage.setSound(!1),kp(this.currentLight,this.ring),this.stage.hold(this.asked,this.ring)}load(e){return this.stage.load(e,this.office.loader)}joints(e){const t=rT(e,this.stand);this.asked=this.asked.map((n,s)=>t[s]??n),this.heard=performance.now(),this.joined=!0,this.stage.hold(this.asked,this.ring)}limits(e){for(const t of Array.isArray(e.joints)?e.joints:[]){const n=Ds.findIndex(s=>J0[s]===t?.name);(Ds[n]==="shoulder"||Ds[n]==="elbow")&&typeof t.stand=="number"&&t.stand>0&&t.stand<4096&&(this.stand[n]=t.stand)}}light(e){this.currentLight=e,kp(e,this.ring,this.accent),this.stage.hold(this.asked,this.ring)}matchRing(e){this.accent=e?[1,3,5].map(t=>(parseInt(e.slice(t,t+2),16)/255)**2.2):void 0,this.light(this.currentLight)}age(){const e=this.heard?(performance.now()-this.heard)/1e3:1/0;return this.joined=e<1,e}said(){return[...this.asked]}ringNow(){return Array.from(this.ring.slice(0,3))}drawn(){return this.stage.drawn()}}const xn={id:"lamp",name:"Lamp",senses:["camera","sound","say","lamp","touch","feel"],joints:["pitch","roll","yaw","shoulder","elbow"],head:"wrist_roll",model:"lamp.glb",skinSlots:{shell:["Level 1"]},matchRing:(i,e)=>i.matchRing(e),create:(i,e,t)=>new aT(i,e,t)},Bp=`
varying vec3 shellPosition;
varying vec3 shellNormal;
`,oT=i=>{i.vertexShader=Bp+i.vertexShader.replace("#include <begin_vertex>",`
    #include <begin_vertex>
    shellPosition = position;
    shellNormal = normal;
  `),i.fragmentShader=Bp+i.fragmentShader.replace("#include <map_fragment>",`
    vec3 weights = pow(abs(normalize(shellNormal)), vec3(6.0));
    weights /= dot(weights, vec3(1.0));
    vec3 p = shellPosition * 8.0;
    diffuseColor.rgb *= weights.x * texture2D(map, p.zy).rgb
                      + weights.y * texture2D(map, p.xz).rgb
                      + weights.z * texture2D(map, p.xy).rgb;
  `)};function lT(i,e){const t=new Set;i.traverse(r=>{if(r instanceof ht)for(const a of Array.isArray(r.material)?r.material:[r.material])a instanceof dn&&e.includes(a.name)&&t.add(a)});const n=[...t].map(r=>({mat:r,color:r.color.clone(),map:r.map,roughness:r.roughness,metalness:r.metalness,onBeforeCompile:r.onBeforeCompile}));let s;return r=>{s?.dispose(),s=void 0,r&&(s=new fs(r.canvas),s.colorSpace=Ot,s.wrapS=s.wrapT=Zn);for(const{mat:a,color:o,...l}of n)r&&s?(a.color.set(16777215),a.map=s,a.metalness=r.metalness,a.roughness=r.roughness,a.onBeforeCompile=oT):(Object.assign(a,l),a.color.copy(o)),a.needsUpdate=!0}}function cT(i,e,t,n){const s=[];e.traverse(o=>{o instanceof ht&&s.push(o)});let r;i.addEventListener("pointerdown",o=>{r=o.isPrimary&&o.button===0?o:void 0});const a=o=>!r||r.pointerId!==o.pointerId||Math.hypot(r.clientX-o.clientX,r.clientY-o.clientY)>5;i.addEventListener("pointermove",o=>{a(o)&&(r=void 0)}),i.addEventListener("pointercancel",()=>{r=void 0}),i.addEventListener("pointerup",o=>{if(a(o))return;r=void 0;const l=i.getBoundingClientRect(),c=new re(2*(o.clientX-l.left)/l.width-1,1-2*(o.clientY-l.top)/l.height),h=new ad;h.setFromCamera(c,t);for(const d of s)d instanceof Rs&&d.computeBoundingSphere();const[u]=h.intersectObjects(s,!1);u&&i.dispatchEvent(new CustomEvent("mirror:lamp-pick",{cancelable:!0,detail:{hit:u,pointer:o}}))&&n(o)})}const Z0=28;function Q0(i,e){return typeof i!="string"?e:i.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g,"").slice(0,Z0).replace(/[\ud800-\udbff]$/,"").trim()||e}function hT(i,e,t){let n;try{n=JSON.parse(i??"{}")}catch{}return{match:n?.match===!0,name:Q0(n?.name,t),skin:e.includes(n?.skin)?n.skin:"original"}}const uT="arcade",dT="Arcade",fT="pixel",pT=["#141b46","#00c5dc","#ff6090","#ffda51","#fdf2c0"],mT=.08,gT=.36,bT=7,vT={id:uT,name:dT,pattern:fT,colors:pT,metalness:mT,roughness:gT,seed:bT},_T="carrara",xT="Carrara",yT="veins",ST=["#f3f1eb","#879394","#b6b6b3","#bf9959"],MT=.05,wT=.25,TT=5,ET={id:_T,name:xT,pattern:yT,colors:ST,metalness:MT,roughness:wT,seed:TT},AT="graffiti",RT="Graffiti",CT="spray",PT=["#352164","#06c6b2","#f44c92","#f9ed58","#fff7ec"],LT=.06,DT=.43,NT=8,IT={id:AT,name:RT,pattern:CT,colors:PT,metalness:LT,roughness:DT,seed:NT},FT="loom",UT="Loom",OT="weave",kT=["#4c1539","#dc5a69","#ffbe67","#fbe4b4"],BT=0,zT=.83,GT=17,HT={id:FT,name:UT,pattern:OT,colors:kT,metalness:BT,roughness:zT,seed:GT},VT="nebula",WT="Nebula",qT="stars",XT=["#110d39","#4934ae","#a343a4","#397eba","#fffbca"],jT=.22,KT=.28,$T=9,YT={id:VT,name:WT,pattern:qT,colors:XT,metalness:jT,roughness:KT,seed:$T},JT="porcelain",ZT="Porcelain",QT="petals",eE=["#fffaea","#174b99","#198787","#f29c45"],tE=.02,nE=.21,iE=11,sE={id:JT,name:ZT,pattern:QT,colors:eE,metalness:tE,roughness:nE,seed:iE},rE="prism",aE="Prism",oE="foil",lE=["#9deded","#f9aad9","#fff1b5","#9deded","#b6a6fd"],cE=.42,hE=.17,uE=10,dE={id:rE,name:aE,pattern:oE,colors:lE,metalness:cE,roughness:hE,seed:uE},fE="sunset-73",pE="Sunset 73",mE="stripes",gE=["#ed5718","#992e1a","#ff8526","#ffc550","#fff0bb"],bE=.09,vE=.32,_E=6,xE={id:fE,name:pE,pattern:mE,colors:gE,metalness:bE,roughness:vE,seed:_E},yE="terrazzo",SE="Terrazzo",ME="chips",wE=["#ffeace","#e4664f","#266970","#18324a","#eaaa41","#f9f9eb"],TE=0,EE=.54,AE=29,RE={id:yE,name:SE,pattern:ME,colors:wE,metalness:TE,roughness:EE,seed:AE},CE="tide",PE="Tide",LE="waves",DE=["#123551","#59b8ba","#fcf4d9","#2c7691"],NE=.13,IE=.34,FE=18,UE={id:CE,name:PE,pattern:LE,colors:DE,metalness:NE,roughness:IE,seed:FE},OE="titanium",kE="Titanium",BE="brushed",zE=["#9da9b2","#e0e7ea","#69747c"],GE=.81,HE=.32,VE=3,WE={id:OE,name:kE,pattern:BE,colors:zE,metalness:GE,roughness:HE,seed:VE},qE="walnut",XE="Walnut",jE="grain",KE=["#7b452f","#3e2118","#ac6b48","#502517","#de9a61"],$E=0,YE=.49,JE=4,ZE={id:qE,name:XE,pattern:jE,colors:KE,metalness:$E,roughness:YE,seed:JE},QE=["chips","brushed","grain","veins","stripes","pixel","spray","stars","foil","petals","waves","weave"],zp=i=>typeof i=="number"&&i>=0&&i<=1;function eA(i){const e=new Set(["original"]);return i.filter(t=>{const n=t;return typeof n?.id!="string"||!/^[a-z0-9-]+$/.test(n.id)||e.has(n.id)||typeof n.name!="string"||!n.name.trim()||n.name.length>24||!n.pattern||!QE.includes(n.pattern)||!Number.isSafeInteger(n.seed)||!zp(n.roughness)||!zp(n.metalness)||!Array.isArray(n.colors)||n.colors.length<3||n.colors.length>8||!n.colors.every(s=>typeof s=="string"&&/^#[0-9a-f]{6}$/i.test(s))?!1:(e.add(n.id),!0)})}const Ko=eA(Object.values([vT,ET,IT,HT,YT,sE,dE,xE,RE,UE,WE,ZE]));function Gp(i,e=512){const t=document.createElement("canvas");t.width=t.height=e;const n=t.getContext("2d");n.scale(e/512,e/512);let s=i.seed;const r=()=>(s=Math.imul(1664525,s)+1013904223>>>0)/4294967296,a=i.colors;n.fillStyle=a[0],n.fillRect(0,0,512,512);const o=Math.PI*2,l=u=>a[1+u%(a.length-1)],c=(u,d,f)=>{n.beginPath(),n.arc(u,d,f,0,o),n.fill()};function h(u){const d=s;for(const f of[-512,0,512])for(const m of[-512,0,512])s=d,n.save(),n.translate(f,m),u(),n.restore()}switch(i.pattern){case"brushed":case"grain":case"veins":{const u=i.pattern==="grain",d=i.pattern==="brushed";h(()=>{for(let f=0;f<(d?650:u?135:18);f++){const m=r()*512;n.strokeStyle=l(f),n.lineWidth=d?1:1+r()**4*9,n.globalAlpha=.08+r()*.45,n.beginPath();for(let b=0;b<=512;b+=d?512:4){const g=o*b/512,p=17*Math.sin(g+m*.012)+4*Math.sin(3*g+m*.03),x=d?0:u?p:-b+2*p+3*Math.sin(13*g)+r()*6;n.lineTo(b,m+x)}n.stroke()}});break}case"foil":{const u=n.createLinearGradient(0,0,256,256);[...a,a[0]].forEach((d,f)=>u.addColorStop(f/a.length,d));for(let d=0;d<2;d++)for(let f=0;f<2;f++)n.save(),n.translate(d*512,f*512),n.scale(d?-1:1,f?-1:1),n.fillStyle=u,n.fillRect(0,0,256,256),n.restore();break}case"stripes":a.slice(1).forEach((u,d)=>{n.strokeStyle=u,n.lineWidth=34,n.beginPath();for(let f=0;f<=512;f+=4)n.lineTo(f,136+34*d+65*Math.sin(o*f/512));n.stroke()});break;case"pixel":for(let u=0;u<16;u++)for(let d=0;d<16;d++){const f=(u+Math.round(2*Math.sin(o*d/16))+16)%8;n.fillStyle=l(f),(f<3||r()<.14)&&n.fillRect(32*d,32*u,32,32)}break;case"stars":h(()=>{for(let u=0;u<14;u++){const d=r()*512,f=d+r()*170-85,m=n.createRadialGradient(d,f,0,d,f,165);m.addColorStop(0,l(u%(a.length-2))+"dd"),m.addColorStop(1,a[0]+"00"),n.fillStyle=m,c(d,f,165)}n.fillStyle=a.at(-1);for(let u=0;u<320;u++){const d=r()*512,f=r()*512;c(d,f,1+3*r()**4),u<8&&(n.fillRect(d-9,f-1,18,2),n.fillRect(d-1,f-9,2,18))}});break;case"spray":h(()=>{for(let u=0;u<13;u++){n.save(),n.translate(r()*512,r()*512),n.rotate(r()*o),n.lineCap="round",n.lineWidth=6+r()*24,n.fillStyle=n.strokeStyle=l(u),n.beginPath(),n.moveTo(-120,20),n.lineTo(26,-60),n.lineTo(-20,35),n.quadraticCurveTo(60,-30,140,10),n.stroke();for(let d=0;d<55;d++)c(r()*190-95,r()*100-50,r()*4);n.restore()}});break;case"petals":for(let u=0;u<16;u++){n.save(),n.translate(64+u%4*128,64+Math.floor(u/4)*128),n.rotate(r()*o),n.fillStyle=l(u%2);for(let d=0;d<6;d++)n.rotate(o/6),n.beginPath(),n.ellipse(34,0,19+r()*8,9+r()*6,.18,0,o),n.fill();n.fillStyle=a.at(-1),c(0,0,10),n.restore()}break;case"waves":for(let u=0;u<=9;u++)for(let d=-1;d<=4;d++){const f=128*d+64*(u%2),m=64*u;n.fillStyle=a[0],c(f,m,84),n.lineWidth=5;for(let b=0;b<7;b++)n.strokeStyle=l(b),n.beginPath(),n.arc(f,m,78-b*11,Math.PI,o),n.stroke()}break;case"weave":for(let u=0;u<512;u+=8)for(let d=0;d<512;d+=8){const f=(d+u)%16===0,m=(f?d:u)%128;m>=80||(n.fillStyle=l(m<48?0:m<64?1:2),n.fillRect(d,u,f?6:8,f?8:6))}break;case"chips":for(let u=0;u<300;u++){n.save();const d=3+r()**2*17;n.translate(d+r()*(512-2*d),d+r()*(512-2*d)),n.rotate(r()*Math.PI),n.fillStyle=a[1+u%(a.length-1)],n.beginPath(),n.moveTo(-d,-d*.23),n.lineTo(.4*d,-.7*d),n.lineTo(d,.3*d),n.lineTo(-.55*d,.8*d),n.fill(),n.restore()}}return t}function tA(i,e,t){const n="mirror.customize.v1."+xn.id,s=document.querySelector("#customize-body"),r=document.querySelector("#lamp-name");s.innerHTML=`
    <label for="display-name">Display name</label>
    <input id="display-name" maxlength="${Z0}" autocomplete="off" dir="auto" aria-describedby="name-help">
    <small id="name-help">Your wake word stays the same.</small>
    <div class="finish-label">Skin <button type="button">Original</button></div>
    <div class="finishes" role="group" aria-label="Robot skin"></div>
    <label class="match-ring"><input type="checkbox"> Match ring to skin</label>
    <small role="status">Saved here for the 3D robot only.</small>`;const a=s.querySelector("input"),o=s.querySelector("[role=status]"),l=s.querySelector(".finishes");let c=null;const h=()=>{o.textContent="Storage unavailable. Changes last until you reload."};try{c=localStorage.getItem(n)}catch{h()}const u=hT(c,Ko.map(v=>v.id),xn.name),d=()=>{try{localStorage.setItem(n,JSON.stringify(u))}catch{h()}},f=(v=!0)=>{e(),v&&(a.focus(),a.select())};r.onclick=()=>f(),r.title="Customize your robot",r.dir="auto",r.textContent=a.value=u.name,a.placeholder=xn.name,a.oninput=()=>{r.textContent=u.name=Q0(a.value,xn.name),d()},a.onblur=()=>{a.value=u.name},a.onkeydown=v=>{v.key==="Enter"&&!v.isComposing&&a.blur()};let m;const b=s.querySelector("[type=checkbox]");b.parentElement.hidden=!t,b.checked=u.match;function g(){const v=Ko.find(M=>M.id===u.skin);b.disabled=!v,t?.(u.match?v?.colors[1]:void 0)}b.onchange=()=>{u.match=b.checked,g(),d()};const p=new Map;function x(v){const M=Ko.find(w=>w.id===v);u.skin=v;for(const[w,_]of p)_.setAttribute("aria-pressed",String(w===v));g(),m?.(M&&{...M,canvas:Gp(M)})}const y=s.querySelector("button");y.onclick=()=>{x("original"),d()},p.set("original",y);for(const v of Ko){const M=v.id,w=document.createElement("button");w.type="button";const _=Gp(v,96);_.className="finish-swatch",w.append(_,v.name),w.onclick=()=>{x(M),d()},l.append(w),p.set(M,w)}return x(u.skin),(v,M)=>{m=lT(v,xn.skinSlots.shell),x(u.skin),cT(i,v,M,w=>f(w.pointerType==="mouse")),i.dispatchEvent(new CustomEvent("mirror:model",{detail:{model:v,camera:M}}))}}const eg="mirror.layout.3",hl=i=>document.getElementById("fold-"+i),tg=()=>["side","messages"].map(i=>document.getElementById(i)),pr=i=>Array.from(i.querySelectorAll(":scope > details"));let pu=()=>{};function ng(){return tg().flatMap((i,e)=>pr(i).map(t=>({id:t.id.slice(5),side:e,closed:t.hidden,folded:!t.open})))}function ig(){try{localStorage.setItem(eg,JSON.stringify(ng()))}catch{}}function mr(){ig(),pu()}function ud(i){const e=hl(i);e&&(document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,document.getElementById("panel-menu").hidePopover(),e.hidden=!1,e.open=!0,mr(),e.querySelector("summary").focus({preventScroll:!0}),e.scrollIntoView({block:"nearest"}))}function nA(i,e){for(const h of["camera","sound","say","lamp","touch","feel"])e.includes(h)||hl(h)?.remove();const[t,n]=tg(),s=[...pr(t),...pr(n)],r=document.getElementById("panel-menu"),a=new Map,o=ng();function l(h){const u=h.filter(d=>s.includes(hl(d.id)));for(const[d,f]of o.entries()){if(u.some(g=>g.id===f.id))continue;const m=o.slice(0,d).reverse().find(g=>g.side===f.side&&u.some(p=>p.id===g.id&&p.side===f.side)),b=m?u.findIndex(g=>g.id===m.id)+1:0;u.splice(b,0,f)}for(const d of u){const f=hl(d.id);(d.side===1?n:t).append(f),f.open=!d.folded,f.hidden=!!d.closed}}try{const h=localStorage.getItem(eg),u=localStorage.getItem("mirror.layout.2"),d=JSON.parse(h??u??localStorage.getItem("mirror.layout.1")??"[]"),f=["learn","camera","sound","lamp","customize","topics","publish"],m=d.length===f.length&&d.every((b,g)=>b.id===f[g]&&b.side===+(g>=3)&&!b.closed&&b.folded===g>=5);l(!h&&m?[]:h||u?d:d.filter(b=>b.id!=="learn"&&b.id!=="customize"))}catch{}window.addEventListener("pagehide",ig);const c=document.createElement("button");c.textContent="Reset layout",c.onclick=()=>{l(o.slice()),document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,t.scrollTop=n.scrollTop=0,mr(),r.hidePopover()},r.append(c),pu=()=>{for(const[d,f]of a)f.checked=!d.hidden;const h=!document.getElementById("panels").hidden,u=document.getElementById("inspect");u.setAttribute("aria-expanded",String(h)),u.querySelector("span").textContent=h?"Hide all panes":"Show all panes",i()};for(const h of s){const u=h.querySelector("summary"),d=u.firstChild.textContent.trim(),f=document.createElement("label"),m=document.createElement("input");m.type="checkbox",f.className="pane-switch",f.append(d,m),r.append(f),a.set(h,m),m.onchange=()=>{m.checked?ud(h.id.slice(5)):(h.hidden=!0,mr())},h.ontoggle=mr,u.title="Drag to rearrange · Alt + arrow keys to move",u.setAttribute("aria-keyshortcuts","Alt+ArrowUp Alt+ArrowDown Alt+ArrowLeft Alt+ArrowRight"),u.onkeydown=b=>{if(!b.altKey||b.ctrlKey||b.metaKey||!b.key.startsWith("Arrow"))return;b.preventDefault();const g=h.parentElement,p=pr(g).filter(w=>!w.hidden),x=p.indexOf(h);b.key==="ArrowLeft"&&g!==t&&t.append(h),b.key==="ArrowRight"&&g!==n&&n.append(h),b.key==="ArrowUp"&&p[x-1]?.before(h),b.key==="ArrowDown"&&p[x+1]?.after(h);const y=h.parentElement,v=pr(y).filter(w=>!w.hidden),M=y===t?"left":"right";document.getElementById("pane-status").textContent=`${d}, ${M} column, ${v.indexOf(h)+1} of ${v.length}`,u.focus(),mr()},u.onpointerdown=b=>{if(b.button||!b.isPrimary)return;const g=u.getBoundingClientRect(),p=document.createElement("div");p.className="drag-label",p.textContent=d;let x,y;const v=()=>{u.onpointermove=u.onpointerup=u.onpointercancel=null,p.remove(),h.classList.remove("moving"),document.querySelector(".drop-before")?.classList.remove("drop-before"),document.querySelector(".drop-end")?.classList.remove("drop-end")};u.setPointerCapture(b.pointerId),u.onpointercancel=v,u.onpointermove=M=>{!x&&Math.hypot(M.clientX-b.clientX,M.clientY-b.clientY)<6||(h.classList.add("moving"),p.isConnected||document.body.append(p),p.style.cssText=`position:fixed;width:${g.width}px;left:${M.clientX-b.clientX+g.left}px;top:${M.clientY-b.clientY+g.top}px`,y?.classList.remove("drop-before"),x?.classList.remove("drop-end"),x=M.clientX<innerWidth/2?t:n,y=pr(x).find(w=>{const _=w.getBoundingClientRect();return!w.hidden&&w!==h&&M.clientY<_.top+_.height/2}),y?y.classList.add("drop-before"):x.classList.add("drop-end"))},u.onpointerup=()=>{if(v(),!x)return;const M=w=>w.preventDefault();u.addEventListener("click",M,{once:!0}),setTimeout(()=>u.removeEventListener("click",M),0),x.insertBefore(h,y??null),mr()}}}pu()}function iA(i,e,t){let n;i.addEventListener("pointerdown",s=>{n=s.isPrimary&&s.button===0?s:void 0}),i.addEventListener("pointercancel",()=>{n=void 0}),i.addEventListener("pointermove",s=>{n&&Math.hypot(s.clientX-n.clientX,s.clientY-n.clientY)>5&&(n=void 0)}),i.addEventListener("click",s=>{const r=n;if(n=void 0,!r||Math.hypot(s.clientX-r.clientX,s.clientY-r.clientY)>5||e.state.phase!=="open"||e.info?.name!=="simulated lamp-bridge"||![...e.services.values()].some(o=>o.name==="sim/sense"))return;const a=i.getBoundingClientRect();t(2*(s.clientX-a.left)/a.width-1,1-2*(s.clientY-a.top)/a.height)&&e.call("sim/sense",{sense:"touch",value:"pet"}).catch(o=>e.onStatus?.(2,String(o)))})}const sA="foxglove.websocket.v1",Hp=1,rA=3,aA=2,Vp=5e3,oA=1e3,lA=3e4,cA=50,Wp=3e4,hA=3e3,uA="the lamp turned this page down: it takes only its own page, opened at its own address or name and port, and pages on this computer",dA=3e4,fA=new TextDecoder,Yc=new TextEncoder,qp=i=>{const e=fA.decode(i);try{return JSON.parse(e)}catch{return e}};class pA{url;info=null;state={phase:"connecting"};channels=new Map;services=new Map;onState=()=>{};onChannels=()=>{};onServices=()=>{};onStatus=()=>{};onMessage=()=>{};onRefused=()=>{};socket=null;wanted=new Map;overheard=new Map;subscriptions=new Map;byTopic=new Map;published=new Map;pending=new Map;nextId=1;retries=0;turnedDown=0;taken=!1;attempt=0;timer=0;now;sent=new Map;refusals=new Map;retryTimer=0;probe;constructor(e,t={}){this.url=e,this.now=t.now??(()=>performance.now()),this.probe=t.probe??mA,t.refused?this.setState({phase:"refused",why:t.refused}):this.open()}subscribe(e,t){let n=this.wanted.get(e);return n||this.wanted.set(e,n=new Set),n.add(t),this.bind(),()=>{const s=this.wanted.get(e);if(!s?.delete(t)||s.size>0)return;this.wanted.delete(e),this.refusals.delete(e)&&this.retryLater();const r=this.byTopic.get(e);r!==void 0&&(this.byTopic.delete(e),this.subscriptions.delete(r),this.send({op:"unsubscribe",subscriptionIds:[r]}))}}overhear(e,t){let n=this.overheard.get(e);return n||this.overheard.set(e,n=new Set),n.add(t),()=>{const s=this.overheard.get(e);s?.delete(t)&&s.size===0&&this.overheard.delete(e)}}reading(e){return(this.wanted.get(e)?.size??0)>0}refusalOf(e){const t=this.refusals.get(e);if(!t)return null;const n=this.now();return t.retriedAt&&n-t.retriedAt>Vp?(this.refusals.delete(e),null):{why:t.why,retryInMs:t.retriedAt?0:Math.max(0,t.retryAt-n)}}channelOf(e){for(const t of this.channels.values())if(t.topic===e)return t}publish(e,t){const n=this.ready();if(!this.info?.capabilities.includes("clientPublish"))throw new Error("this bridge takes no messages (no clientPublish)");let s=this.published.get(e);s===void 0&&(s=this.nextId++,this.published.set(e,s),this.send({op:"advertise",channels:[{id:s,topic:e,encoding:"json",schemaName:this.channelOf(e)?.schemaName||"json"}]}),this.sentOn(e).advertise=this.now()),this.sentOn(e).publish=this.now();const r=Yc.encode(JSON.stringify(t)),a=new Uint8Array(5+r.length);a[0]=Hp,new DataView(a.buffer).setUint32(1,s,!0),a.set(r,5),n.send(a)}call(e,t,n=dA){try{const s=this.ready();if(!this.info?.capabilities.includes("services"))throw new Error("this bridge offers no services");const r=[...this.services.values()].find(d=>d.name===e);if(!r)throw new Error(`the bridge has no service "${e}"`);const a=r.request?.encoding||this.info.supportedEncodings?.[0]||"json",o=this.nextId++,l=Yc.encode(a),c=Yc.encode(JSON.stringify(t)),h=new Uint8Array(13+l.length+c.length),u=new DataView(h.buffer);return h[0]=aA,u.setUint32(1,r.id,!0),u.setUint32(5,o,!0),u.setUint32(9,l.length,!0),h.set(l,13),h.set(c,13+l.length),new Promise((d,f)=>{const m=window.setTimeout(()=>{this.pending.delete(o),f(new Error(`no reply in ${Math.round(n/1e3)} s`))},n);this.pending.set(o,{resolve:d,reject:f,timer:m}),s.send(h)})}catch(s){return Promise.reject(s instanceof Error?s:new Error(String(s)))}}ready(){if(!this.socket||this.state.phase!=="open")throw new Error("not connected to the lamp");return this.socket}setState(e){this.state=e,this.onState(e)}open(){const e=this.attempt+=1;this.setState({phase:"connecting"});let t;try{t=new WebSocket(this.url,[sA])}catch(s){this.lost(s instanceof Error?s.message:String(s));return}t.binaryType="arraybuffer",this.socket=t;let n=!1;t.onopen=()=>{n=!0,this.taken=!0,this.retries=0,this.turnedDown=0,this.setState({phase:"open"})},t.onmessage=s=>{typeof s.data=="string"?this.text(s.data):s.data instanceof ArrayBuffer&&this.binary(s.data)},t.onclose=s=>{if(this.socket!==t)return;const r=s.reason||(s.code===1006?"no answer":`closed (${s.code})`);this.lost(r),!n&&!this.taken&&s.code===1006&&this.look(e)}}look(e){const t=new AbortController;let n=!1;const s=a=>{n||(n=!0,clearTimeout(r),t.abort(),e===this.attempt&&(this.turnedDown=a?this.turnedDown+1:0,this.turnedDown>=2&&this.refuse()))},r=window.setTimeout(()=>s(!1),hA);this.probe(this.url,t.signal).then(s,()=>s(!1))}refuse(){clearTimeout(this.timer),this.setState({phase:"refused",retryInMs:Wp,why:uA}),this.timer=window.setTimeout(()=>this.open(),Wp)}lost(e){this.socket=null,this.info=null,this.channels.clear(),this.services.clear(),this.subscriptions.clear(),this.byTopic.clear(),this.published.clear(),this.sent.clear(),this.refusals.clear(),clearTimeout(this.retryTimer);for(const n of this.pending.values())clearTimeout(n.timer),n.reject(new Error(`the connection was lost (${e})`));this.pending.clear(),this.onChannels(),this.onServices();const t=Math.min(5e3,500*2**this.retries);this.retries=Math.min(this.retries+1,4),this.setState({phase:"closed",retryInMs:t,why:e}),clearTimeout(this.timer),this.timer=window.setTimeout(()=>this.open(),t)}send(e){this.socket?.readyState===WebSocket.OPEN&&this.socket.send(JSON.stringify(e))}bind(){if(this.state.phase!=="open")return;const e=[],t=this.now();for(const n of this.wanted.keys()){if(this.byTopic.has(n))continue;const s=this.refusals.get(n);if(s&&!s.retriedAt&&s.retryAt>t)continue;const r=this.channelOf(n);if(!r)continue;const a=this.nextId++;this.byTopic.set(n,a),this.subscriptions.set(a,{topic:n,channel:r.id,heard:!1}),e.push({id:a,channelId:r.id}),this.sentOn(n).subscribe=t,s&&(s.retriedAt=t)}e.length&&this.send({op:"subscribe",subscriptions:e}),this.retryLater()}sentOn(e){let t=this.sent.get(e);return t||this.sent.set(e,t={}),t}retryLater(){clearTimeout(this.retryTimer),this.retryTimer=0;let e=1/0;for(const[t,n]of this.refusals)!n.retriedAt&&this.wanted.has(t)&&!this.byTopic.has(t)&&this.channelOf(t)&&(e=Math.min(e,n.retryAt));e!==1/0&&(this.retryTimer=window.setTimeout(()=>this.bind(),Math.max(cA,e-this.now())))}answer(e,t){const n=this.now(),s=h=>h!==void 0&&n-h<=Vp;let r=/^channel (\d+)(?:: only json is taken, not .*| is advertised already| was not advertised)$/.exec(t);if(r){const h=Number(r[1]),u=[...this.published].find(([,d])=>d===h)?.[0];u!==void 0&&this.refusePublish(u,t,!0);return}if(r=/^a message on (.+) is not JSON$/.exec(t)){this.published.has(r[1])&&this.refusePublish(r[1],t,!1);return}if(r=/^there is no channel (\d+)$/.exec(t)){const h=Number(r[1]);for(const[u,d]of[...this.subscriptions])d.channel===h&&this.refuseSubscription(u,t);return}if(r=/^subscription (\d+) is in use already$/.exec(t)){this.refuseSubscription(Number(r[1]),t);return}if(/^\d+ subscriptions are held already, the most$/.test(t)){const h=[...this.subscriptions].filter(([,u])=>!u.heard).map(([u])=>u);h.length&&this.send({op:"unsubscribe",subscriptionIds:h});for(const u of h)this.refuseSubscription(u,t);return}let a="";for(const h of new Set([...this.wanted.keys(),...this.published.keys(),...this.sent.keys()]))t.startsWith(`${h}: `)&&h.length>a.length&&(a=h);if(!a)return;const o=this.sent.get(a)??{},l=this.byTopic.get(a),c=l!==void 0&&this.subscriptions.get(l)?.heard===!1;e>=2&&c&&s(o.subscribe)?this.refuseSubscription(l,t):e>=2&&this.published.has(a)&&s(o.advertise)?this.refusePublish(a,t,!0):e>=2&&c?this.refuseSubscription(l,t):e===1&&this.published.has(a)&&s(o.publish)&&this.refusePublish(a,t,!1)}refuseSubscription(e,t){const n=this.subscriptions.get(e);if(!n)return;this.subscriptions.delete(e),this.byTopic.get(n.topic)===e&&this.byTopic.delete(n.topic);const s=(this.refusals.get(n.topic)?.tries??0)+1,r=Math.min(lA,oA*2**(s-1));this.refusals.set(n.topic,{why:t,tries:s,retryAt:this.now()+r,retriedAt:0}),this.retryLater()}refusePublish(e,t,n){const s=this.published.get(e);n&&s!==void 0&&(this.published.delete(e),this.send({op:"unadvertise",channelIds:[s]})),this.onRefused(e,t)}text(e){let t;try{t=JSON.parse(e)}catch{return}switch(t.op){case"serverInfo":this.info={name:String(t.name??""),capabilities:Array.isArray(t.capabilities)?t.capabilities.map(String):[],supportedEncodings:Array.isArray(t.supportedEncodings)?t.supportedEncodings.map(String):void 0,sessionId:typeof t.sessionId=="string"?t.sessionId:void 0},this.onState(this.state);break;case"status":{const n=Number(t.level)||0,s=String(t.message??"");n>=1&&this.answer(n,s),this.onStatus(n,s);break}case"advertise":for(const n of t.channels??[])typeof n?.id=="number"&&typeof n.topic=="string"&&this.channels.set(n.id,n);this.bind(),this.onChannels();break;case"unadvertise":for(const n of t.channelIds??[]){const s=this.channels.get(n)?.topic;this.channels.delete(n);for(const[r,a]of this.subscriptions)a.channel===n&&(this.subscriptions.delete(r),this.byTopic.get(a.topic)===r&&this.byTopic.delete(a.topic));s!==void 0&&!this.channelOf(s)&&this.refusals.delete(s)}this.bind(),this.onChannels();break;case"advertiseServices":for(const n of t.services??[])typeof n?.id=="number"&&typeof n.name=="string"&&this.services.set(n.id,n);this.onServices();break;case"unadvertiseServices":for(const n of t.serviceIds??[])this.services.delete(n);this.onServices();break;case"serviceCallFailure":{const n=this.pending.get(Number(t.callId));if(!n)break;this.pending.delete(Number(t.callId)),clearTimeout(n.timer),n.reject(new Error(String(t.message??"the call failed")));break}}}binary(e){if(e.byteLength<1)return;const t=new DataView(e),n=t.getUint8(0);if(n===Hp&&e.byteLength>=13){const s=this.subscriptions.get(t.getUint32(1,!0));if(!s)return;const r=t.getBigUint64(5,!0);s.heard=!0,this.refusals.delete(s.topic),this.onMessage(s.topic,r);const a=new Uint8Array(e,13),o=qp(a);for(const l of[...this.wanted.get(s.topic)??[],...this.overheard.get(s.topic)??[]])try{l(o,a.byteLength,r)}catch(c){console.error(`[mirror] a reader of ${s.topic} failed`,c)}}else if(n===rA&&e.byteLength>=13){const s=t.getUint32(5,!0),r=t.getUint32(9,!0),a=this.pending.get(s);if(!a||13+r>e.byteLength)return;this.pending.delete(s),clearTimeout(a.timer),a.resolve(qp(new Uint8Array(e,13+r)))}}}function mA(i,e){const t=i.replace(/^ws(s?):\/\//i,"http$1://");return fetch(t,{mode:"no-cors",cache:"no-store",signal:e}).then(()=>!0,()=>!1)}function gA(i,e){let t;function n(){if(t&&(t=void 0,i.state.phase==="open"))try{i.publish("sim/camera",{on:!1})}catch{}}function s(){const r=t;t=void 0,r?.stop()}return i.subscribe("sim/camera/source",r=>{const{source:a,id:o}=r;a==="webcam"&&t&&t.id===o?(t.active=!0,e("Webcam · this tab")):(t?.active&&s(),e(a==="webcam"?"Webcam · other tab (hidden)":a==="test-card"?"Simulator test card":"Camera off"))}),{start(r){const a=crypto.randomUUID();t={id:a,active:!1,stop:r},i.publish("sim/camera",{on:!0,id:a})},release:n,disconnected(){s(),e("")}}}function bA(i,e){let t=!1,n=0;return{enable(s){t=s,s?n||i():e()},async microphone(s){n++,t&&e();try{return await s()}finally{--n===0&&t&&i()}}}}const vA=200,Xp=320,Jc=16e3,mu=60,sg=i=>{let e="";for(let t=0;t<i.length;t+=32768)e+=String.fromCharCode(...i.subarray(t,t+32768));return btoa(e)};async function _A(i,e){const t=i.reduce((c,h)=>c+h.length,0);if(!t)return"";const n=new OfflineAudioContext(1,Math.min(mu*Jc,Math.ceil(t*Jc/e)),Jc),s=n.createBuffer(1,t,e);let r=0;for(const c of i)s.copyToChannel(new Float32Array(c),0,r),r+=c.length;const a=n.createBufferSource();a.buffer=s,a.connect(n.destination),a.start();const o=(await n.startRendering()).getChannelData(0),l=new DataView(new ArrayBuffer(o.length*2));return o.forEach((c,h)=>l.setInt16(h*2,Math.round(Math.max(-1,Math.min(1,c))*32767),!0)),sg(new Uint8Array(l.buffer))}const xA=URL.createObjectURL(new Blob([`
  registerProcessor('mirror-tap', class extends AudioWorkletProcessor {
    process(inputs) { const one = inputs[0][0]; if (one) this.port.postMessage(one.slice()); return true; }
  });`],{type:"text/javascript"}));function yA(i,e,t,n,s,r){const a=v=>[...i.services.values()].some(M=>M.name===v),o=v=>v instanceof Error?v.message:String(v),l={camera:0,mic:0,speaker:0};let c=()=>{};const h=()=>{l.camera+=1,n?.release(),c(),c=()=>{}},d=bA(async()=>{const v=l.camera+=1;let M=null;r?.("Waiting for camera…");try{M=await navigator.mediaDevices.getUserMedia({video:{width:640,height:480},audio:!1});const w=M;if(v!==l.camera){w.getTracks().forEach(I=>I.stop());return}c=()=>w.getTracks().forEach(I=>I.stop());const _=document.createElement("video");if(_.muted=!0,_.playsInline=!0,_.srcObject=M,await _.play(),v!==l.camera){M.getTracks().forEach(I=>I.stop());return}const S=document.createElement("canvas");S.width=Xp,S.height=Math.round(Xp*_.videoHeight/_.videoWidth)||240;const L=S.getContext("2d");let A=!1;n?.start(h);const R=window.setInterval(()=>{L.drawImage(_,0,0,S.width,S.height),!(A||i.state.phase!=="open")&&(A=!0,S.toBlob(I=>{(I?.arrayBuffer()??Promise.resolve(null)).then(C=>{if(!C||v!==l.camera||i.state.phase!=="open")return;const U=Date.now();i.publish("camera/jpeg",{timestamp:{sec:Math.floor(U/1e3),nsec:U%1e3*1e6},frame_id:"webcam",data:sg(new Uint8Array(C)),format:"jpeg"})}).finally(()=>{A=!1})},"image/jpeg",.7))},vA),N=M;c=()=>{window.clearInterval(R),N.getTracks().forEach(I=>I.stop()),_.srcObject=null}}catch(w){if(M?.getTracks().forEach(_=>_.stop()),v!==l.camera)return;h(),r?.(w instanceof DOMException&&w.name==="NotAllowedError"?"Camera blocked. Allow it in browser settings, then toggle the camera to retry.":"Camera unavailable. Check the connection and toggle the camera to retry."),t(`No camera: ${o(w)}`)}},h);let f=null;const m=()=>{l.speaker+=1,f&&(window.clearInterval(f.renew),f.unsubscribe(),f.stopLines(),f.context.close(),i.state.phase==="open"&&a("sim/speaker")&&i.call("sim/speaker",{on:!1}).catch(()=>{})),f=null},b=()=>{const v=l.speaker+=1,M=new AudioContext;M.resume().catch(()=>t("Allow sound in this tab to hear the simulator."));let w=null,_=Promise.resolve(),S=0,L=0;const A=C=>{if(L>=5)return;L+=1;const U=S;_=_.then(async()=>{if(U!==S||v!==l.speaker)return;const B=await i.call("sim/speech",{text:C},3e4);if(U!==S||v!==l.speaker)return;const H=Uint8Array.from(atob(B.pcm),Y=>Y.charCodeAt(0)),J=new DataView(H.buffer),G=M.createBuffer(1,Math.max(1,H.length>>1),B.rate),j=G.getChannelData(0);for(let Y=0;Y<H.length>>1;Y+=1)j[Y]=J.getInt16(Y*2,!0)/32768;await new Promise(Y=>{w=M.createBufferSource(),w.buffer=G,w.connect(M.destination),w.onended=()=>Y(),w.start(),oc("speaker",j,B.rate)})}).catch(B=>{v===l.speaker&&t(`Could not speak: ${o(B)}`)}).finally(()=>{L-=1})},R=()=>{S+=1,oc("speaker",new Float32Array,0);try{w?.stop()}catch{}},N=i.subscribe("voice/said",C=>{const U=C;M.state==="running"&&typeof U?.text=="string"&&U.text.trim()&&U.finished!==!1&&A(U.text)}),I=()=>{v===l.speaker&&i.state.phase==="open"&&a("sim/speaker")&&i.call("sim/speaker",{on:M.state==="running"}).catch(()=>{})};M.onstatechange=I,I(),f={context:M,renew:window.setInterval(I,2e3),stopLines:R,unsubscribe:N}};let g,p;const x=()=>{l.mic+=1,g=void 0,s?.(0),p?.(),p=void 0,e.disabled=!0,e.hidden=!0};e.onclick=async()=>{if(!g||e.disabled)return;const v=l.mic;e.disabled=!0;try{const{parts:M,rate:w}=g(),_=await _A(M,w);if(v!==l.mic)return;if(!_){t("No sound came from the microphone.");return}const S=await i.call("sim/listen",{pcm:_},45e3);v===l.mic&&t(S.heard?"Heard: "+S.heard:"Heard no words.")}catch(M){v===l.mic&&t("Could not hear that: "+o(M))}finally{v===l.mic&&(e.disabled=!1)}};const y=async()=>{const v=l.mic+=1;let M=null,w=null;const _=()=>{M?.getTracks().forEach(S=>S.stop()),w&&w.state!=="closed"&&w.close()};try{if(M=await d.microphone(()=>navigator.mediaDevices.getUserMedia({audio:!0,video:!1})),v!==l.mic){_();return}if(p=_,w=new AudioContext,await w.audioWorklet.addModule(xA),v!==l.mic||(await w.resume(),v!==l.mic))return;let S=[];const L=w.sampleRate;let A=0;const R=new AudioWorkletNode(w,"mirror-tap");R.port.onmessage=N=>{if(v===l.mic){if(oc("mic",N.data,L),s){let I=0;for(const C of N.data)I+=C*C;s(Math.sqrt(I/N.data.length))}if(a("sim/listen")&&(S.push(N.data),A+=N.data.length,A>mu*L)){const I=S.splice(0,Math.max(1,Math.floor(S.length/mu)));for(const C of I)A-=C.length}}},w.createMediaStreamSource(M).connect(R),R.connect(w.destination),p=()=>{R.port.onmessage=null,S=[],_()},g=()=>{const N=S;return S=[],A=0,{parts:N,rate:L}},e.hidden=e.disabled=!a("sim/listen")}catch(S){if(v!==l.mic)return;x(),t(`No microphone: ${o(S)}`)}};return{discardMic:x,startMic(){y()},setCamera:d.enable,setSpeaker(v){v?a("sim/speech")&&b():m()}}}const SA={parts:[{title:"Light ring",about:"The LEDs set the colour and brightness around the face.",programs:["light"],node:"5_wrist_pitch",materials:["Level 6","Level 47","Level 28"],try:"light_colour"},{device:"camera",title:"Camera",about:"The lens sends pictures to programs that see the room.",programs:["camera","eyes"],node:"5_wrist_pitch",materials:["Level 13","Level 80","Level 3"],try:"camera/jpeg",readings:["room/presence"],simulation:{"Someone arrives":{sense:"people",value:"1"},"Someone leaves":{sense:"people",value:"0"}}},{title:"Touch pads",about:"A touch on the head becomes a control event.",programs:["controls"],node:"5_wrist_pitch",materials:["Level 1"],try:"controls/touch",readings:["controls/touch","controls/pet"]},{title:"Pitch",about:"Tilts the head up and down.",programs:["body"],node:"5_wrist_pitch",try:"body/mood"},{title:"Roll",about:"Leans the head from side to side.",programs:["body"],node:"4_wrist_roll",try:"body/mood"},{title:"Elbow",about:"Bends the arm in the middle.",programs:["body"],node:"3_elbow_pitch",try:"body/mood"},{title:"Shoulder",about:"Raises and lowers the arm from the base.",programs:["body"],node:"2_base_pitch",try:"body/mood"},{title:"Yaw",about:"Turns the robot left and right at the base.",programs:["body"],node:"1_base_yaw",try:"body/mood"},{device:"mic",title:"Microphones",about:"Pick up speech and sudden sounds. Try a clap.",programs:["mic1","mic2","ears"],node:"wrist_roll",offset:[0,-18],try:"ears/level",readings:["ears/level","ears/sudden"],simulation:{Clap:{sense:"hear",value:"clap"}}},{device:"speaker",title:"Speaker",about:"Plays speech and other sounds.",programs:["voice","speaker","speaker1","volume"],node:"0_base",offset:[-28,-12],try:"voice/say"},{title:"Air sensors",about:"Measure the temperature and humidity around the robot.",programs:["air"],node:"0_base",offset:[28,-12],try:"air/state",readings:["air/state"],simulation:{"Stuffy air":{sense:"air",value:"stuffy"},"Fresh air":{sense:"air",value:"fresh"}}}],fields:{"room/presence":{someone:{true:"Someone is here",false:"Nobody here"}},"ears/level":{level_db:"Room {value} dBFS"},"ears/sudden":{peak_db:"Last sudden sound {value} dBFS"},"controls/touch":{source:"Last touch from {value}"},"controls/pet":{contact_id:"Head pat #{value}"},"air/state":{feel:"{value}",co2_ppm:"CO₂ {value} ppm",temperature:"{value} °C",temperature_c:"{value} °C",humidity:"{value}% RH",humidity_pct:"{value}% RH",pm2_5:"PM2.5 {value} µg/m³"}},calls:{"voice/say":{label:"Say hi",request:{text:"Hi!"}},"body/mood":{label:"Nod",request:{gesture:"nod"}},light_colour:{label:"Light blue",request:{colour:"blue"}}},readers:{"mic1/audio":"ears","mic2/audio":"eyes","camera/image":"seen","ears/sudden":"expression","speaker1/play":"speaker"},watch:{"ears/sudden":"mic","ears/level":"mic","room/presence":"camera","controls/touch":"","air/state":""},topics:{"camera/jpeg":"A compressed picture from the camera","camera/image":"A frame for vision programs","body/joint_states":"The angle of each joint in radians","body/limits":"How far each joint can turn","body/gesture":"Which gesture began or ended","controls/state":"Touch, button and privacy switch positions","controls/touch":"A tap on the head","air/state":"Temperature, humidity and air readings","light/state":"The chosen colour and brightness","light/drawn":"The light showing right now","ears/level":"How loud the room sounds","ears/sudden":"A sharp sound such as a clap","mic1/audio":"Microphone samples for room sounds","mic2/audio":"Microphone samples for speech","mic2/sleep_audio":"Room sounds during sleep","speaker1/play":"Audio queued for playback","voice/heard":"Words the robot heard","voice/said":"Words the robot spoke","voice/state":"What the voice program is doing","voice/privacy":"Which voice inputs are private","room/presence":"Whether someone is nearby","humans/faces/tracked":"Faces the robot can follow","health/state":"How the robot is running","world/state":"What the robot knows about its surroundings",diagnostics:"Status reports from robot programs","schedule/next":"The next scheduled task","ears/classes":"Kinds of sound detected in the room","lamp/did":"The last thing the robot did","tasks/status":"Progress of current tasks"}},jp={lamp:SA};function MA(i){return Object.hasOwn(jp,i)?jp[i]:{fields:{},parts:[],calls:{},readers:{},topics:{},watch:{}}}const Ll=i=>i.split("/")[0]||"Other";function wA(i){return!i||typeof i!="object"||!("tools"in i)||!Array.isArray(i.tools)?[]:i.tools.flatMap(e=>typeof e?.name=="string"?[e.name]:[])}function Kp(i,e){const t=new Map;function n(r,a,o){t.has(r)||t.set(r,{topics:[],services:[],actions:[]}),t.get(r)[a].push(o)}for(const r of new Set(i.topics))n(Ll(r),"topics",r);for(const r of i.services)n(Ll(r),"services",r);for(const r of i.actions)n(r.split(/[_/]/)[0],"actions",r);const s=e.parts.filter(r=>r.programs.some(a=>t.has(a)));return{programs:t,parts:s}}function TA(i,e){const t=n=>e.flatMap(s=>i.get(s)?.[n]??[]);return{topics:t("topics"),services:t("services"),actions:t("actions")}}function EA(i,e,t,n){const s=i.try,r=n.calls[s];if(r&&e.services.includes(s))return{...r,name:s};if(r&&e.actions.includes(s)&&t.includes("actions/call"))return{name:"actions/call",label:r.label,request:{name:s,args:r.request}};const a=e.topics.includes(s)?s:e.topics[0];return a?{name:a,label:"Read "+a}:void 0}function $p(i,e,t,n){return e!=="simulated lamp-bridge"||!t.includes("sim/sense")?[]:Object.entries(i.simulation??{}).map(([s,r])=>({label:s,name:"sim/sense",request:r,off:n,part:i.title}))}function AA({name:i,request:e}){const t=JSON.stringify(i),n=JSON.stringify(e),s=o=>"'"+o.replaceAll("'","'\\''")+"'",r=e?`print(pai.call(${t}, ${n}))`:`with pai.listen(${t}, seconds=10) as stream:
        for message in stream:
            print(message)
            break`,a=e?`console.log(await robot.call(${t}, ${n}));`:`for await (const message of robot.listen(${t}, { seconds: 10 })) {
    console.log(message);
    break;
  }`;return{CLI:e?`pai call ${s(i)} ${s(n)}`:`pai echo --once --timeout 10 -- ${s(i)}`,Python:`import pai

with pai.connect():
    ${r}`,JavaScript:`import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  ${a}
} finally {
  robot.close();
}`}}function RA(i,e){if(!e||typeof e!="object")return"";const t=e;return Object.entries(i).flatMap(([n,s])=>{const r=t[n];if(typeof r!="string"&&typeof r!="number"&&typeof r!="boolean")return[];const a=String(r);return typeof s=="string"?s.replace("{value}",()=>a):Object.hasOwn(s,a)?s[a]:[]}).join(" · ")}function CA(i,e){let t,n=[],s,r=0;const a=document.createElement("div");i.after(a);const o=[],l=new Map;let c;const h=new $n({color:16760165,side:mn});h.onBeforeCompile=v=>{v.vertexShader=v.vertexShader.replace("#include <begin_vertex>",`#include <begin_vertex>
  transformed += normalize(normal) * 0.004;`)},h.customProgramCacheKey=()=>"learn-outline";function u(v,M){const w=v.material;if(!(w instanceof dn))return;const _=w.clone();_.emissive.setHex(16750916),_.emissiveIntensity=M,v.material=_,o.push(()=>{v.material===_&&(v.material=w),_.dispose()})}function d(v){const M=v instanceof Rs?new Rs(v.geometry,h):new ht(v.geometry,h);M instanceof Rs&&v instanceof Rs&&M.bind(v.skeleton,v.bindMatrix),M.raycast=()=>{},M.castShadow=M.receiveShadow=!1,v.add(M),o.push(()=>M.removeFromParent())}function f(){for(const v of o.splice(0))v();for(const[v,M]of l)M===s?(u(v,.65),d(v)):M===c&&u(v,.3)}function m(v,M){n=v,s=M;for(const A of o.splice(0))A();if(l.clear(),c&&!v.includes(c)&&(c=void 0),a.replaceChildren(),cancelAnimationFrame(r),!t||!n.length)return;const{model:w,camera:_}=t,S=[];for(const A of n){const R=w.getObjectByName(A.node);if(R)if(A.offset){const[N,I]=A.offset,C=document.createElement("button");C.className="learn-pin",C.title=A.title,C.setAttribute("aria-label",A.title),C.setAttribute("aria-pressed",String(M===A)),C.onclick=()=>e(A),a.append(C);const U=R.children.length&&!("isBone"in R)?R.worldToLocal(new Bn().setFromObject(R).getCenter(new D)):new D,B=new D;S.push(()=>{B.copy(U).applyMatrix4(R.matrixWorld).project(_),C.hidden=Math.abs(B.z)>1,C.style.transform=`translate(${(B.x+1)*innerWidth/2+N}px,${(1-B.y)*innerHeight/2+I}px)`})}else R.traverse(N=>{!(N instanceof ht)||l.has(N)||A.materials&&!A.materials.includes(N.material.name)||l.set(N,A)})}f();function L(){for(const A of S)A();r=requestAnimationFrame(L)}S.length&&L()}i.addEventListener("mirror:model",v=>{t=v.detail,m(n,s)});let b;i.addEventListener("mirror:lamp-pick",v=>{b=void 0;const M=l.get(v.detail.hit.object);M&&e(M)}),i.addEventListener("pointerdown",v=>{b=v.isPrimary&&v.button===0?v:void 0}),i.addEventListener("pointercancel",()=>{b=void 0});const g=new ad;function p(v,M){if(!t||!l.size)return;const w=i.getBoundingClientRect();g.setFromCamera(new re(2*(v-w.left)/w.width-1,1-2*(M-w.top)/w.height),t.camera);for(const S of l.keys())S instanceof Rs&&S.computeBoundingSphere();const _=g.intersectObjects([...l.keys()],!1)[0];return _&&l.get(_.object)}function x(v){i.style.cursor=v?"pointer":"",v!==c&&(c=v,f())}let y;return i.addEventListener("pointermove",v=>{if(v.pointerType==="touch"||v.buttons)return x(void 0);y||requestAnimationFrame(()=>{const M=y;y=void 0,x(p(M.clientX,M.clientY))}),y=v}),i.addEventListener("pointerleave",()=>x(void 0)),i.addEventListener("click",v=>{if(!b||Math.hypot(v.clientX-b.clientX,v.clientY-b.clientY)>5)return;const M=p(v.clientX,v.clientY);M&&e(M)}),m}function _t(i,e="",t=""){const n=document.createElement(i);return n.textContent=e,n.className=t,n}function Nn(i,e){const t=_t("button",i);return t.onclick=e,t}function Yp(i){const e=_t("div");for(const[t,n]of Object.entries(i))e.append(_t("h4",t),_t("div",n.join(" · ")||"None advertised"));return e}function Jp(i,e,t,n,s=!0){const r=_t("output"),a=_t("pre"),o=_t("div","","learn-row"),l=_t("div","","learn-row");let c=t[0],h="CLI",u=()=>{};function d(){a.textContent=AA(c)[h];for(const p of o.children)p.setAttribute("aria-pressed",String(p.textContent===h));for(const[p,x]of[...l.children].entries())x.setAttribute("aria-pressed",String(t[p]===c))}function f(p){for(const[x,y]of[...l.querySelectorAll("button")].entries())y.disabled=p||!!t[x].off,y.title=t[x].off?"Turn on the "+t[x].off+" above to try this.":""}function m(p){r.textContent=p instanceof Error?p.message:s?(JSON.stringify(p)??"Done").slice(0,180):"✓ "+c.label+(c.part?" · see "+c.part:""),f(!1)}async function b(p){if(c=p,d(),f(!0),r.textContent=p.request?"Calling…":"Waiting for one message…",p.request)try{m(await e.call(p.name,p.request))}catch(x){m(x)}else{const x=e.subscribe(p.name,v=>{u(),m(v)}),y=setTimeout(()=>{x(),m(new Error("No message in 10 seconds"))},1e4);u=()=>{x(),clearTimeout(y)}}}for(const p of t)l.append(Nn((s?"Try · ":"")+p.label,()=>b(p)));if(f(!!n),n&&(r.textContent="Turn on the "+n+" above to try this."),!s)return i.append(l,r),()=>u();for(const p of["CLI","Python","JavaScript"])o.append(Nn(p,()=>{h=p,d()}));d();const g=Nn("Copy",async()=>{try{await navigator.clipboard.writeText(a.textContent??""),g.textContent="Copied"}catch{window.getSelection()?.selectAllChildren(a),g.textContent="Select & copy"}setTimeout(()=>{g.textContent="Copy"},1800)});return i.append(l,r,o,a,g),()=>u()}const hr=[["This is your robot","This is {name}, live. It moves and lights up as the real one does. Drag to look around."],["It senses","It sees, hears and feels. Click a part of it to see what that part senses."],["It runs programs","Small programs each do one job, like seeing or moving. How it works shows them at work."],["Topics and services","A topic is a stream of messages anyone can read. A service is a question with an answer."],["Now try it","Press Try on any part to make it act, then copy the same line into your own program."]];function PA(i,e){const t="mirror.tour.1",n=_t("aside");n.id="learn-tour",n.setAttribute("aria-label","Robot tour"),n.setAttribute("aria-live","polite"),document.body.append(n);let s=0;const r=()=>{n.hidden=!0};function a(o){s=o,n.hidden=!1;const[l,c]=hr[o],h=(b,g,p)=>{const x=Nn(g,()=>a(p));return x.className="tour-arrow",x.setAttribute("aria-label",b),x.disabled=p<0||p>=hr.length,x},u=_t("div","","tour-dots");hr.forEach(([b],g)=>{const p=Nn("",()=>a(g));p.setAttribute("aria-label",`Step ${g+1} of ${hr.length}: ${b}`),g===o&&p.setAttribute("aria-current","step"),u.append(p)});const d=Nn("Skip",r);d.className="tour-skip";const f=_t("div","","tour-row");f.append(h("Back","‹",o-1),u,o===hr.length-1?Nn("Start exploring",()=>{r(),i()}):h("Next","›",o+1));const m=_t("div","","tour-head");m.append(_t("h4",l),d),n.replaceChildren(m,_t("p",c.replace("{name}",e())),f)}n.addEventListener("keydown",o=>{o.key==="Escape"&&r(),o.key==="ArrowRight"&&s<hr.length-1&&a(s+1),o.key==="ArrowLeft"&&s>0&&a(s-1)}),window.addEventListener("mirror:tour",()=>a(0)),n.hidden=!0;try{if(localStorage.getItem(t))return;localStorage.setItem(t,"seen")}catch{}a(0)}function LA(i,e){const t=MA(e),n=document.getElementById("learn-body"),s=n.closest("details"),r=document.getElementById("panels"),a=document.getElementById("topics");let o,l=[],c=[],h=new Set,u=Kp({topics:[],services:c,actions:[]},t),d,f=!1,m="";const b=[],g=new Map,p=CA(document.querySelector("#stage"),A=>x(!1,A));function x(A,R){A||(m=""),f=A,d=R,y(),n.scrollTop=0,s.scrollIntoView({block:"nearest"})}function y(){for(const I of b.splice(0))I();g.clear();const A=!r.hidden&&!s.hidden&&s.open,R=typeof d=="object"&&u.parts.includes(d)?d:void 0;if(p(A&&!f?u.parts:[],R),!A)return;const N=_t("div","","learn-row learn-nav");if(N.append(Nn("Parts",()=>x(!1)),Nn("How it works",()=>x(!0)),Nn("Tour",()=>window.dispatchEvent(new Event("mirror:tour")))),N.children[Number(f)].setAttribute("aria-pressed","true"),n.replaceChildren(N),!u.programs.size){n.append(_t("p","Waiting for robot declarations…"));return}if(R){const I=TA(u.programs,R.programs);n.append(_t("h3",R.title),_t("p",R.about));const C=EA(R,I,c,t),U=$p(R,i.info?.name,c),B=R.device&&!Kt[R.device]?R.device:void 0;for(const J of R.readings??[]){if(!h.has(J)||!t.fields[J]||(I.topics.includes(J)||I.topics.push(J),B))continue;const G=_t("div","","learn-reading");G.title=J,G.hidden=!0,n.append(G),b.push(i.subscribe(J,j=>{const Y=RA(t.fields[J],j);Y&&Y!==G.textContent&&(G.textContent=Y,G.hidden=!1)}))}U.length&&n.append(_t("h4","Simulator"));const H=[...U,...C?[C]:[]];H.length&&b.push(Jp(n,i,H,B)),U.length&&I.services.push("sim/sense"),n.append(Yp(I))}else if(f)if(typeof d=="string"&&u.programs.has(d))n.append(Nn("← All programs",()=>{m="",x(!0)}),_t("h3",d),Yp(u.programs.get(d)));else{n.append(_t("p","Lines flash on messages Mirror receives. Select a program for details."));const I=_t("input");I.type="search",I.placeholder="Find a program or topic",I.setAttribute("aria-label","Search programs, topics, services and actions"),I.value=m;const C=_t("p","No matching programs."),U=new Map,B=()=>{m=I.value;const J=m.trim().toLowerCase();C.hidden=!1;for(const[G,j]of U)G.hidden=!j.includes(J),G.hidden||(C.hidden=!0)};n.append(I,C);const H=J=>Nn(J,()=>x(!0,J));for(const[J,G]of u.programs){const j=_t("section","","learn-group"),Y=H(J);j.append(Y);for(const pe of G.topics){const he=_t("div","","learn-edge"),V=t.readers[pe],ce=_t("span",pe);he.append(ce,V&&u.programs.has(V)?H(V):_t("small","Mirror")),g.set(pe,ce),j.append(he)}for(const pe of[...G.services,...G.actions])j.append(_t("small","↳ "+pe+"()"));U.set(j,[J,...G.topics,...G.services,...G.actions].join(" ").toLowerCase()),n.append(j)}I.oninput=B,B(),b.push(...Object.entries(t.watch).filter(([J,G])=>g.has(J)&&(!G||Kt[G])).map(([J])=>i.subscribe(J,()=>{})))}else{n.append(_t("p",u.parts.length?"Click a part on the robot or choose one here.":"See How it works for available programs."));const I=_t("div","","learn-row");for(const U of u.parts)I.append(Nn(U.title,()=>x(!1,U)));n.append(I);const C=u.parts.flatMap(U=>$p(U,i.info?.name,c,U.device&&!Kt[U.device]?U.device:void 0));C.length&&(n.append(_t("h4","Try in the simulator")),b.push(Jp(n,i,C,void 0,!1)))}}const v=i.onMessage;i.onMessage=(A,R)=>{v(A,R);const N=g.get(A);if(!N||N.closest("[hidden]")||N.getAnimations().length||matchMedia("(prefers-reduced-motion: reduce)").matches)return;const I=[{color:"#ffbd65",borderColor:"#ffbd65"},{}];N.animate(I,350),N.closest("section").firstElementChild.animate(I,350)};function M(){c=[...i.services.values()].map(R=>R.name);const A=[...i.channels.values()].map(R=>R.topic).sort();h=new Set(A),u=Kp({topics:A,services:c,actions:l},t),y()}const w=i.onChannels;i.onChannels=()=>{w();for(const A of a.querySelectorAll(".topic")){const R=A.dataset.topic;if(A.querySelector(".learn-description"))continue;const N=R.split("/").slice(1).join(" ").replaceAll("_"," "),I=t.topics[R]??[Ll(R),N].join(" · ");A.querySelector(".topic-head").append(_t("small",I,"learn-description"))}_(),M()};function _(){let A="";for(const R of a.querySelectorAll(".topic")){const N=Ll(R.dataset.topic);!R.hidden&&N!==A?R.dataset.program=N:delete R.dataset.program,R.hidden||(A=N)}}document.getElementById("filter").addEventListener("input",_);const S=i.onServices;i.onServices=()=>{S();const A=[...i.services.values()].find(R=>R.name==="actions/tools");o!==A&&(o=A,l=[],A&&i.call(A.name,{}).then(R=>{A===o&&(l=wA(R),M())}).catch(()=>{})),M()};const L=new MutationObserver(y);for(const A of[s,r])L.observe(A,{attributeFilter:["hidden","open"]});return PA(()=>{ud("learn"),x(!1)},()=>document.getElementById("lamp-name")?.textContent?.trim()||"your robot"),y(),A=>{(f||!d||typeof d=="object"&&d.device===A)&&y()}}const Zp=.15,DA=.6,NA=400;class rg{blocks=0;lost=0;cancelled=0;header=null;level=0;heardAt=0;context=null;gain=null;next=0;queued=[];volume=.8;makeContext;constructor(e){this.makeContext=e??(()=>new AudioContext({latencyHint:"interactive"}))}get playing(){return this.context!==null}get pending(){return this.queued.length}async start(){if(this.context)return!0;const e=this.makeContext(),t=e.createGain();t.gain.value=this.volume,t.connect(e.destination),this.context=e,this.gain=t,this.forget();try{Qp(e)&&await e.resume()}catch(n){throw this.context===e&&this.stop(),n}return this.context===e}stop(){const e=this.context;this.context=null,this.gain=null,this.cancel(),this.forget(),e&&Qp(e)&&e.close().catch(()=>{})}restart(){this.cancel(),this.forget()}setVolume(e){this.volume=Math.min(1,Math.max(0,e)),this.gain&&(this.gain.gain.value=this.volume)}levelAt(e=performance.now()){return this.heardAt&&e-this.heardAt<NA?this.level:0}quietFor(e=performance.now()){return this.heardAt?(e-this.heardAt)/1e3:1/0}push(e,t=performance.now()){const n=e,s=n?.audio;if(!s||typeof n.pcm_b64!="string")return;const r=Number(s.sample_rate),a=Number(s.channels)||1;if(!(r>=3e3&&r<=384e3)||a<1||a>8||s.sample_format&&s.sample_format!=="S16LE")return;const o=Number(s.sequence)||0,l=this.header;if(l&&(l.sample_rate!==r||l.channels!==a))this.restart();else if(l){const x=o-l.sequence;x>1&&(this.lost+=x-1)}this.header={sample_rate:r,channels:a,sample_format:"S16LE",sequence:o};const c=IA(n.pcm_b64),h=Math.floor(c.length/2/a);if(h===0)return;const u=new DataView(c.buffer,c.byteOffset,c.byteLength),d=this.context,f=d?d.createBuffer(a,h,r):null;let m=0;for(let x=0;x<a;x+=1){const y=f?.getChannelData(x);for(let v=0;v<h;v+=1){const M=u.getInt16((v*a+x)*2,!0)/32768;m+=M*M,y&&(y[v]=M)}}if(this.level=Math.sqrt(m/(h*a)),this.heardAt=t,this.blocks+=1,!d||!f||!this.gain)return;const b=d.currentTime,g=h/r;for(;this.queued.length&&this.queued[0].end<=b;)this.queued.shift();this.next<b+.01?this.next=b+Zp:this.next+g>b+DA&&(this.cancelled+=this.queued.length,this.cancel(),this.next=b+Zp);const p=d.createBufferSource();p.buffer=f,p.connect(this.gain),p.start(this.next),this.queued.push({source:p,end:this.next+g}),this.next+=g}cancel(){for(const{source:e}of this.queued){try{e.stop()}catch{}e.disconnect()}this.queued=[],this.next=0}forget(){this.header=null,this.level=0,this.heardAt=0,this.blocks=0,this.lost=0,this.cancelled=0}}function Qp(i){return typeof OfflineAudioContext<"u"&&i instanceof OfflineAudioContext?!1:typeof i.close=="function"}function IA(i){const e=atob(i),t=new Uint8Array(e.length);for(let n=0;n<e.length;n+=1)t[n]=e.charCodeAt(n);return t}class FA{phase="off";topic="";note="";player;read;changed;attempt=0;stopReading=null;constructor(e,t,n=()=>{}){this.player=e,this.read=t,this.changed=n}toggle(){return this.phase==="off"?this.start():(this.stop(),Promise.resolve())}async start(){if(this.phase!=="off")return;const e=++this.attempt;this.phase="starting",this.note="",this.changed();let t=!1,n="";try{t=await this.player.start()}catch(s){n=s instanceof Error?s.message:String(s)}if(e===this.attempt){if(!t){this.player.stop(),this.phase="off",this.note=n?`no sound: ${n}`:"",this.changed();return}this.phase="on",this.bind(),this.changed()}}stop(){this.attempt+=1,this.unbind(),this.player.stop(),this.phase="off",this.changed()}choose(e){e!==this.topic&&(this.topic=e,this.phase==="on"&&(this.unbind(),this.player.restart(),this.bind(),this.changed()))}lost(){this.player.restart(),this.changed()}bind(){this.topic&&!this.stopReading&&(this.stopReading=this.read(this.topic,e=>this.player.push(e)))}unbind(){this.stopReading?.(),this.stopReading=null}}const UA=i=>{try{return atob(i.slice(0,64)).includes("simulated camera")}catch{return!1}},Zc=60;class OA{least=new Map;note(e,t=Date.now()){if(e<=0n)return;const n=t-Number(e/1000000n),s=Math.floor(t/1e3),r=this.least.get(s);if((r===void 0||n<r)&&this.least.set(s,n),this.least.size>Zc+5)for(const a of this.least.keys())a<=s-Zc&&this.least.delete(a)}lampNowMs(e=Date.now()){const t=Math.floor(e/1e3);let n=null;for(const[s,r]of this.least)s>t-Zc&&(n===null||r<n)&&(n=r);return n===null?null:e-n}}function kA(i,e,t=Date.now()){const{sec:n,nsec:s}=i??{},r=s??0;if(typeof n!="number"||!Number.isFinite(n)||n<=0||typeof r!="number"||!Number.isFinite(r)||r<0||r>=1e9)return{seconds:null,why:"no capture time",basis:"none"};const a=n*1e3+r/1e6,o=e===null?"computer":"lamp",l=((e??t)-a)/1e3;if(l<-1){const c=o==="lamp"?"the lamp's clock":"this computer's clock (the lamp's is not known yet)";return{seconds:null,why:`capture time ${Dl(-l)} ahead of ${c}`,basis:o}}return{seconds:Math.max(0,l),why:"",basis:o}}function Dl(i){if(i<10)return`${i.toFixed(1)} s`;if(i<120)return`${Math.round(i)} s`;const e=Math.round(i/60);return e<60?`${e} min`:`${(i/3600).toFixed(i<36e3?1:0)} h`}const gu=3e3,BA=["yellow","red","green","blue","cyan","purple","orange","pink","white","warm"];function em(i){if(!i||typeof i!="object"||Array.isArray(i))return null;const{on:e,colour:t,level:n}=i;return typeof e!="boolean"||typeof t!="string"||!BA.includes(t)||typeof n!="number"||!Number.isInteger(n)||n<1||n>5?null:{on:e,colour:t,level:n}}class zA{state=null;drawn=null;fromState(e,t=0n,n=performance.now()){const s=em(e);return s&&(this.state={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}fromDrawn(e,t=0n,n=performance.now()){const s=em(e);return s&&(this.drawn={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}now(e=performance.now(),t=null){const n=s=>e-s.arrivedMs<=gu&&(t===null||s.sentMs<=0||t-s.sentMs<=gu);return this.drawn&&n(this.drawn)?{light:this.drawn.light,source:"light/drawn",stale:!1}:this.state?{light:this.state.light,source:"light/state",stale:!n(this.state)}:this.drawn?{light:this.drawn.light,source:"light/drawn",stale:!0}:null}}const GA=8765;function ag(i){const e=i.toLowerCase().replace(/^\[|\]$/g,"").replace(/\.$/,"");return e==="localhost"||e==="::1"||/^127(\.\d{1,3}){3}$/.test(e)||/^::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}$/.test(e)}function Ar(i){let e=i.trim().replace(/^(?:wss?|https?):\/\//i,"").replace(/\/.*$/,"").toLowerCase();if(!e||/[\s@?#]/.test(e))return null;!e.startsWith("[")&&(e.match(/:/g)??[]).length>1&&(e=`[${e}]`);const t=/^(\[[^\]]+\]|[^:[\]]+)(?::(\d{1,5}))?$/.exec(e);return!t||t[2]!==void 0&&!(Number(t[2])>=1&&Number(t[2])<=65535)?null:`${t[1]}:${t[2]??GA}`}function dd(i){if(!i.protocol.startsWith("http")||!i.host||ag(i.hostname))return null;const e=/:\d+$/.test(i.host.replace(/^\[[^\]]*\]/,""));return Ar(e?i.host:`${i.host}:${i.protocol==="https:"?443:80}`)}const og=(i,e="http:")=>`${e==="https:"?"https":"http"}://${i}/`;function HA(i,e,t){const n=Ar(t),s=dd(i);return n?s?n===s&&Ar(e)===s?null:{navigate:og(n,i.protocol)}:n===Ar(e)?null:{lamp:n}:null}function VA(i,e){const t=dd(i),n=e?Ar(e):null;return!t||!n||n===t?null:`${n} takes only its own page and pages on this computer, not ${t}'s`}const He=i=>{const e=document.querySelector(i);if(!e)throw new Error(`Mirror's page has no ${i}`);return e},fn=(i,e="",t="")=>{const n=document.createElement(i);return e&&(n.className=e),t&&(n.textContent=t),n},lg=()=>new Date().toLocaleTimeString("en-GB",{hour12:!1}),eo=new URLSearchParams(window.location.search),WA=window.location.protocol.startsWith("http")&&window.location.host,Si=eo.get("lamp")?.trim()||(WA?window.location.host:"127.0.0.1:8765"),qA=/^wss?:\/\//i.test(Si)?Si:`${window.location.protocol==="https:"?"wss":"ws"}://${Si}/`,cg=VA(window.location,eo.get("lamp")),et=new pA(qA,{refused:cg??void 0});He("#lamp-name").textContent=xn.name;const li=He("#panels"),bu=He("#inspect"),Yl=He("#gallery");He("#room").onclick=()=>Yl.showModal();const to=He("#address");to.value=Si;to.size=Math.max(12,Si.length);to.title=dd(window.location)?"Enter another robot's address to open its own Mirror":"Enter the robot's address (host:port) to connect";to.addEventListener("keydown",i=>{if(i.key!=="Enter")return;const e=HA(window.location,Si,to.value);if(!e)return;if("navigate"in e){window.location.href=e.navigate;return}const t=new URLSearchParams(window.location.search);t.set("lamp",e.lamp),window.location.search=t.toString()});const Qc=He("#lamp-mirror"),eh=Ar(Si);cg&&eh&&(Qc.href=og(eh,window.location.protocol),Qc.textContent=`open ${eh}'s own Mirror`,Qc.hidden=!1);document.title=`Mirror · ${xn.name}`;const $o=He("#link-state"),Nl=He("#server"),hg=He("#counts"),ug=i=>{$o.dataset.phase=i.phase,$o.querySelector("b").textContent=i.phase==="open"?"":i.phase==="connecting"?"connecting…":i.phase==="refused"?"refused":"reconnecting…",$o.title=i.why?Si+" · "+i.why:Si,$o.querySelector("i").setAttribute("aria-label",i.phase==="open"?"Connected":i.phase),Nl.textContent=i.phase==="refused"?i.why??"":et.info?.name??"",Nl.dataset.level=i.phase==="refused"?"2":""},Ps=He("#sim-speech"),Rr=window.speechSynthesis;let no="";const XA=()=>{!Kt.speaker||!no||!Rr||!window.SpeechSynthesisUtterance||Or.includes("sim/speech")||Or.includes("sim/host_speaker")||(Rr.cancel(),Rr.speak(new SpeechSynthesisUtterance(no)))},Da=He("#media-note");let Or="",pn=!1,tm=Xi;const Il=He("#live-room");document.body.dataset.place=Xi;function Jl(i){const e=xr(i);if(i===tm||(i==="live"?Il.hidden:!e))return;tm=i,pn=i==="live",document.body.dataset.place=i;const t=e?.label??"This computer";He("#room span").textContent=t,He("#devices .live-badge").hidden=!pn,He("#room").setAttribute("aria-label","Change room · "+(pn?"LIVE · ":"")+t),Da.hidden=!0,pn||ah("simulated"),_d(""),io=0;for(const n of ba.splice(0))n.element.remove();rn.stop(),Nt?.stage.setPlace(i),Nt?.stage.shot(pn||!eo.has("person")?"hero":"two"),Tg(pn),Wr.restart(),window.dispatchEvent(new CustomEvent("mirror:place",{detail:{id:i}})),pn&&ah("live"),_u("camera"),_u("mic"),Vs()}Il.onclick=()=>{Yl.close(),Jl("live")};window.addEventListener("pagehide",()=>{pn&&Jl(Xi)});function fd(){Or.includes("sim/host_speaker")&&et.call("sim/host_speaker",{on:Kt.speaker}).catch(()=>{})}window.setInterval(()=>{Kt.speaker||fd()},2e3);function dg(){const e=ag(location.hostname)&&Si===location.host&&window.top===window&&!Ps.hidden?[...et.services.values()].map(t=>t.name).filter(t=>["sim/sense","sim/host_speaker","sim/listen","sim/speech","sim/speaker"].includes(t)).sort().join(","):"";e!==Or&&(Or=e,Il.hidden=!e.split(",").includes("sim/sense"),fd(),pn&&Il.hidden&&Jl(Xi),jA())}function jA(){Id(),Da.hidden=!0,Or&&(Rr?.cancel(),Id(yA(et,He("#send-speech"),i=>{Da.textContent=i,Da.hidden=!i},fg,i=>{io=i},_d)))}et.onState=i=>{i.phase!=="open"&&fg.disconnected(),Ps.hidden=i.phase!=="open"||et.info?.name!=="simulated lamp-bridge",dg();const e=i.phase==="open"&&Ps.hidden;document.body.classList.toggle("robot-link",e),pn||ah(e?"robot":"simulated"),Nt&&(Nt.stage.simulated=!Ps.hidden),Ps.hidden&&no&&(no="",Rr?.cancel()),ug(i),Wr.restart(),Vs(),i.phase!=="open"&&(Bl.textContent="voice",Bl.dataset.state="",rn.lost())};const pd=new OA;et.onMessage=(i,e)=>{i!=="camera/jpeg"&&pd.note(e)};et.onStatus=(i,e)=>{Nl.textContent=`${et.info?.name??""}${e?` · ${e}`:""}`,Nl.dataset.level=String(i)};ug(et.state);const KA=He("#lamp-pane"),Ns=He("#lamp-note"),$A=He("#joints"),Oi=He("#light-chip");let Nt=null,Fl,Ul="";const th=i=>{Ul||=i,Ns.textContent=Ul,Ns.dataset.error="true"};try{const i=He("#stage"),e=tA(i,()=>ud("customize"),t=>Nt&&xn.matchRing(Nt,t));Nt=xn.create(i,th,e),eo.has("person")&&(Nt.office.placePerson(eo.get("person")||"type").catch(t=>console.warn("Could not load the person",t)),Nt.stage.shot("two")),Nt.office.headBone=xn.head,iA(He("#stage"),et,(t,n)=>Nt?.office.onHead(t,n,xn.head)??!1),Ns.textContent="bringing in the model",Fl=Nt.load(new URL(xn.model,document.baseURI).href).then(()=>!0,t=>(th(`The robot could not be loaded: ${t instanceof Error?t.message:String(t)}`),!1))}catch(i){th(i instanceof Error?i.message:String(i)),Fl=Promise.resolve(!1)}const YA=xn.joints,JA=YA.map(i=>{const e=fn("dt","",i),t=fn("dd","","–");return $A.append(e,t),t});et.subscribe("body/joint_states",i=>Nt?.joints(i));et.subscribe("body/limits",i=>Nt?.limits(i));const md=new zA;let nm="";const gd=()=>{const i=md.now(performance.now(),pd.lampNowMs()),e=JSON.stringify(i);if(e===nm)return;const t=Oi.querySelector("span"),n=Oi.querySelector("i");if(!i)Oi.dataset.source="",Oi.dataset.stale="false",Oi.title="",t.textContent="light not heard yet",n.style.background="transparent";else{const{light:s,source:r,stale:a}=i;Nt?.light(s),Oi.dataset.on=String(s.on),Oi.dataset.source=r,Oi.dataset.stale=String(a),Oi.title=`${r==="light/drawn"?"What the ring draws (light/drawn)":"The person's light (light/state): the ring has not said lately what it draws"}${a?`. Not said for over ${gu/1e3} s: the lamp may show something else now.`:""}`,t.textContent=`${s.on?`${s.colour} · ${s.level}`:`off (${s.colour})`}${a?" · not current":""}`,n.style.background=s.on?ZA[s.colour]??"#ffb547":"transparent"}nm=e};et.subscribe("light/state",(i,e,t)=>{md.fromState(i,t)&&gd()});et.subscribe("light/drawn",(i,e,t)=>{md.fromDrawn(i,t)&&gd()});window.setInterval(gd,250);const ZA={yellow:"#ffcc00",red:"#ff2a2a",green:"#1fff3a",blue:"#2f6bff",cyan:"#00e5ff",purple:"#a000ff",orange:"#ff6a00",pink:"#ff5a8a",white:"#fff0dc",warm:"#ff9a1f"};Fl.then(i=>{i&&!Ul&&(Ns.textContent="waiting for body/joint_states")});window.setInterval(()=>{if(!Nt)return;const i=Nt.said(),e=Nt.age();i.forEach((t,n)=>{JA[n].textContent=Number.isFinite(e)?`${t.toFixed(1)}°`:"–"}),!(Ul||Ns.textContent==="bringing in the model")&&(Ns.textContent=Number.isFinite(e)?e<1?`live · ${xd("body/joint_states")}`:`no joint states for ${Math.round(e)} s`:"waiting for body/joint_states",Ns.dataset.stale=String(e>=1),KA.dataset.stale=String(e>=1))},200);const qn=He("#camera"),im=He("#camera-note"),Ol=He("#camera-empty"),QA=He("#camera-simulated"),nh=2;let bd=0,cs=0,vd=null,Cr="",kl=!1;function _d(i){Cr="",qn.removeAttribute("src"),Ol.textContent=i||"No picture yet",Ol.hidden=!1,kl=!1,cs=bd=0,vd=null}const fg=gA(et,i=>_d(pn&&!i.startsWith("Webcam")?"Waiting for webcam":i)),eR=i=>{const e=i;if(typeof e?.data!="string"||!e.data||!Ps.hidden&&e.frame_id==="webcam"!==pn)return;Cr=`data:image/${typeof e.format=="string"&&/^[a-z0-9]+$/i.test(e.format)?e.format.toLowerCase():"jpeg"};base64,${e.data}`,kl=UA(e.data),bd+=1,cs=performance.now(),vd=e.timestamp};window.setInterval(()=>{Cr&&(qn.src=Cr,Cr="")},200);const pg=He("#camera-frame");let Cs=null;const mg=i=>{pg.hidden=!i,i&&!Cs?Cs=et.subscribe("camera/jpeg",eR):!i&&Cs&&(Cs(),Cs=null,Cr="",qn.removeAttribute("src"),Ol.hidden=!1,cs=0),gg()};qn.addEventListener("load",()=>{qn.hasAttribute("src")&&(Ol.hidden=!0,qn.dataset.frames=String(bd))});const gg=()=>{const i=qn.naturalWidth?` · ${qn.naturalWidth}×${qn.naturalHeight}`:"",e=cs?(performance.now()-cs)/1e3:1/0,t=cs?kA(vd,pd.lampNowMs()):null,n=e>nh||t?.seconds!==null&&t!==null&&t.seconds>nh;qn.classList.toggle("stale",!!cs&&n),qn.dataset.stale=String(!!cs&&n);const s=t?t.seconds===null?` · ${t.why}`:` · captured ${Dl(t.seconds)} ago${t.basis==="computer"?" (by this computer's clock)":""}`:"",r=e>nh&&Number.isFinite(e)?` · last came ${Dl(e)} ago`:"";QA.hidden=!(Cs&&kl),He("#camera-toggle").title=Kt.camera?kl?"Showing a test card, no live webcam picture":"Show camera feed in Mirror":"Camera off in Mirror",im.textContent=Cs?et.channelOf("camera/jpeg")?`camera/jpeg · ${xd("camera/jpeg")}${i}${s}${r}`:`camera/jpeg · not advertised${s}${r}`:"camera/jpeg · closed: not read",pg.title=im.textContent};window.setInterval(gg,250);mg(!1);const _n=new rg,kn=He("#audio-topic"),tR=He("#audio-note"),nR=He("#meter").querySelector("i"),bg=i=>/^(pai|lamp)_msgs\/Audio$/.test(i.schemaName)||/(^|\/)(audio|sleep_audio|play)$/.test(i.topic);let In="",io=0,ih;const rn=new FA(_n,(i,e)=>et.subscribe(i,e),()=>{kn.setAttribute("aria-busy",String(rn.phase==="starting")),rn.phase==="off"&&(kn.value=In="")});kn.addEventListener("change",()=>{if(In=kn.value,!In){rn.stop();return}rn.choose(In),rn.start()});window.setInterval(()=>{const i=performance.now(),e=rn.phase==="on"?_n.levelAt(i):io,t=e>0?Math.max(0,Math.min(1,(20*Math.log10(e)+60)/60)):0;nR.style.transform=`scaleX(${t.toFixed(3)})`;const n=_n.header,s=_n.quietFor(i),r=`${_n.lost?` · ${_n.lost} lost`:""}${_n.cancelled?` · ${_n.cancelled} skipped to catch up`:""}`,a=In&&!et.channelOf(In)?et.state.phase==="open"?`${In} is not advertised${rn.phase==="on"?": it plays when it is again":""}`:"waiting for the lamp":"";tR.textContent=rn.phase==="starting"?"starting the sound…":rn.phase==="off"?rn.note||a||(kn.options.length?"":"no sound topic"):a||(n?`${(n.sample_rate/1e3).toFixed(n.sample_rate%1e3?1:0)} kHz · ${n.channels===1?"mono":`${n.channels} ch`}${r}${s>1?` · no sound for ${Dl(s)}`:""}`:"waiting for sound")},100);function vg(){kn.disabled=pn||!Kt.speaker||li.hidden||_r("sound");for(const i of kn.options)i.disabled=!!i.value&&!Kt.mic&&!i.value.endsWith("/play");(kn.disabled||kn.selectedOptions[0]?.disabled)&&rn.phase!=="off"&&rn.stop()}function iR(){const i=[...new Set([...et.channels.values()].filter(bg).map(n=>n.topic))].sort(),e=In&&!i.includes(In)?[...i,In].sort():i,t=n=>i.includes(n)?n:`${n} (not advertised)`;(!kn.options.length||e.map(t).join(`
`)!==[...kn.options].slice(1).map(n=>n.text).join(`
`))&&kn.replaceChildren(new Option("Off",""),...e.map(n=>new Option(t(n),n))),kn.value=In,vg(),In&&rn.choose(In)}const sR={heard:He("#captions"),said:He("#said-lines")},Bl=He("#voice-state"),ba=[],sm=(i,e)=>{const t=e;if(typeof t?.text!="string")return;const n=typeof t.request=="number"?t.request:void 0,s=t.finished!==!1;i==="said"&&!Ps.hidden&&s&&(no=t.text,XA());let r=[...ba].reverse().find(l=>l.kind===i&&!l.finished&&l.request===n);const a=sR[i],o=a.scrollHeight-a.scrollTop-a.clientHeight<24;if(!r){const l=fn("li",i);for(l.append(fn("b","",i==="heard"?"Heard: ":"Said: "),fn("span")),r={kind:i,request:n,finished:s,element:l},ba.push(r),a.append(l);ba.length>80;)ba.shift()?.element.remove()}r.finished=s,r.element.classList.toggle("partial",!s),r.element.querySelector("span").textContent=t.text,o&&(a.scrollTop=a.scrollHeight)},rR=()=>et.subscribe("voice/state",i=>{const e=String(i?.state??"");Bl.textContent=e?`voice: ${e}`:"voice",Bl.dataset.state=e}),rm=He("#topics"),aR=He("#topics-note"),_g=He("#filter"),oR=He("#topic-names"),Xn=new Map,lR=200,am=3e3;function xd(i){const e=Xn.get(i);if(!e||!e.count)return"nothing yet";const t=performance.now();for(;e.times.length&&t-e.times[0]>am;)e.times.shift();if(e.times.length>=2){const s=Math.max(t-e.times[0],20),r=(e.times.length-1)*1e3/Math.min(am,s);return`${r>=10?r.toFixed(0):r.toFixed(1)} Hz`}const n=(t-e.last)/1e3;return n<60?`${n.toFixed(0)} s ago`:`${Math.round(n/60)} min ago`}function zl(i,e=0){if(typeof i=="string")return i.length>160?`${i.slice(0,48)}… (${i.length.toLocaleString("en")} characters)`:i;if(e>12||i===null||typeof i!="object")return i;if(Array.isArray(i)){const t=i.slice(0,64).map(n=>zl(n,e+1));return i.length>64?[...t,`… ${i.length-64} more`]:t}return Object.fromEntries(Object.entries(i).map(([t,n])=>[t,zl(n,e+1)]))}function cR(i){const e=fn("div","topic");e.setAttribute("role","listitem"),e.dataset.topic=i.topic;const t=fn("button","topic-head");t.type="button",t.setAttribute("aria-expanded","false");const n=fn("span","names"),s=fn("small","type",i.schemaName);n.append(fn("span","name",i.topic),s);const r=fn("span","rate","–"),a=fn("span","preview");t.append(n,r,a);const o=fn("pre","json");o.hidden=!0,e.append(t,o);const l={topic:i.topic,channel:i,heavy:bg(i),open:!1,gone:!1,latest:void 0,bytes:0,count:0,times:[],last:0,changed:!1,element:e,rate:r,preview:a,body:o,head:t,type:s,stop:null,refused:!1};return a.textContent=vu(l),et.overhear(l.topic,(c,h)=>{l.latest=c,l.bytes=h,l.count+=1,l.last=performance.now(),l.times.push(l.last),l.times.length>400&&l.times.splice(0,l.times.length-400),l.changed=!0}),t.addEventListener("click",()=>{l.open=!l.open,t.setAttribute("aria-expanded",String(l.open)),o.hidden=!l.open,l.changed=!0,xg(l,l.open),yg(l)}),l}const vu=i=>i.heavy?"sound blocks · open to read":"open to read";function xg(i,e){e&&!i.stop?i.stop=et.subscribe(i.topic,()=>{}):!e&&i.stop&&(i.stop(),i.stop=null)}const _r=i=>{const e=document.querySelector("#fold-"+i);return!e||e.hidden||!e.open},om=matchMedia("(max-width: 759px)");function yd(){const i=!li.hidden&&!om.matches,e=Math.ceil(He("#bar").getBoundingClientRect().bottom)+12;document.body.style.setProperty("--top",e+"px"),Nt?.stage.setRoom({left:i?He("#side").offsetWidth+18:0,right:i?He("#messages").offsetWidth+18:0,top:e,bottom:!li.hidden&&om.matches?li.offsetHeight:0})}let sh;const lm=He("#air-readings"),cm=He("#last-touch");let Yo="";const hR=[{pane:"sound",topic:"voice/heard",read:i=>sm("heard",i)},{pane:"say",topic:"voice/said",read:i=>sm("said",i)},{pane:"touch",topic:"controls/touch",read:i=>{cm.textContent=Yo=Ig(i)}},{pane:"touch",topic:"controls/pet",read:()=>{cm.textContent=Yo?Yo+" · Pet":"Pet detected",Yo=""}},{pane:"feel",topic:"air/state",read:i=>{const e=Ng(i);lm.replaceChildren(...e.flatMap(([t,n])=>[fn("dt","",t),fn("dd","",n)])),e.length||lm.append(fn("dt","","No air readings"))}}],rh=new Map;function Vs(){const i=!li.hidden;mg(Kt.camera&&(Wr.active()||i&&!_r("camera")));const e=i&&!_r("sound");vg(),e&&Kt.mic&&!pn?ih??=et.subscribe("ears/level",t=>{const n=t?.level_db;typeof n=="number"&&(io=10**(n/20))}):(ih?.(),ih=void 0,(!pn||!Kt.mic)&&(io=0)),e?sh??=rR():(sh?.(),sh=void 0);for(const{pane:t,topic:n,read:s}of hR){const r=rh.get(n);i&&!_r(t)?r||rh.set(n,et.subscribe(n,s)):r&&(r(),rh.delete(n))}for(const t of Xn.values())t.open&&xg(t,i&&!_r("topics"));yd()}let Jo=null;function ul(i){!i&&document.activeElement instanceof HTMLElement&&(Jo=document.activeElement),li.hidden=!i,bu.setAttribute("aria-expanded",String(i)),bu.querySelector("span").textContent=i?"Hide all panes":"Show all panes",Vs(),He("#panel-menu").hidePopover();const e=document.body.classList.contains("clean")?"[data-device=speaker]":"#menu";(i&&Jo?.checkVisibility({visibilityProperty:!0})?Jo:He(e)).focus({preventScroll:!0}),i&&(Jo=null)}const Wr=ab(et,Kt,qn,Vs);Nt&&(Nt.office.afterDraw=Wr.frame);Fg(i=>{Wr.restart(),_u(i),i==="speaker"&&fd(),i==="speaker"&&!Kt.speaker&&Rr?.cancel(),i==="mic"&&!Kt.mic&&(Da.hidden=!0),Vs()});nA(Vs,xn.senses);bu.onclick=()=>ul(li.hidden);window.addEventListener("resize",yd);new ResizeObserver(yd).observe(He("#bar"));const kr=He("#fullscreen");kr.disabled=!document.fullscreenEnabled;kr.onclick=async()=>{try{document.fullscreenElement?await document.exitFullscreen():await document.documentElement.requestFullscreen()}catch{kr.title="Full screen is unavailable in this window"}};document.addEventListener("fullscreenchange",()=>{kr.setAttribute("aria-pressed",String(!!document.fullscreenElement)),kr.title=document.fullscreenElement?"Exit full screen (F)":"Full screen (F)"});document.addEventListener("keydown",i=>{if(!(Yl.open||i.defaultPrevented||i.isComposing||i.repeat)&&!(i.key==="Escape"&&i.composedPath().includes(document.getElementById("learn-tour")))){if(i.key==="Escape"&&document.fullscreenElement){document.exitFullscreen();return}if(!(i.key==="Escape"&&He("#panel-menu").matches(":popover-open"))){if(i.key==="Escape"&&document.body.classList.contains("clean")){document.body.classList.remove("clean"),ul(!0);return}if(i.key==="Escape"&&!li.hidden){ul(!1);return}i.ctrlKey||i.metaKey||i.altKey||i.target?.closest?.("input,select,textarea,[contenteditable]")||(i.key.toLowerCase()==="f"&&kr.click(),i.key.toLowerCase()==="t"&&(document.body.classList.toggle("clean",!li.hidden),ul(li.hidden)))}}});Vs();function yg(i){const e=et.reading(i.topic),t=e?et.refusalOf(i.topic):null;if(i.element.classList.toggle("refused",t!==null),t){i.refused=!0,i.rate.textContent="refused",i.preview.textContent=`refused by the bridge: ${t.why} · ${t.retryInMs?`asked again in ${Math.ceil(t.retryInMs/1e3)} s`:"asked again"}`;return}if(i.refused&&(i.refused=!1,i.changed=!0,i.count===0&&(i.preview.textContent=e?"":vu(i))),i.element.classList.toggle("unread",!e),!e){i.rate.textContent="–",i.preview.textContent=vu(i),i.count=0,i.times=[],i.latest=void 0;return}if(i.rate.textContent=i.count?xd(i.topic):"nothing yet",!i.changed||(i.changed=!1,i.count===0))return;const n=zl(i.latest),s=typeof n=="string"?n:JSON.stringify(n);i.preview.textContent=s.length>400?`${s.slice(0,400)}…`:s,i.open&&(i.body.textContent=`${typeof n=="string"?n:JSON.stringify(n,null,2)}

${i.bytes.toLocaleString("en")} bytes · ${lg()}`)}function Sg(){const i=_g.value.trim().toLowerCase();let e=0;for(const n of Xn.values()){const s=i!==""&&!n.topic.toLowerCase().includes(i)&&!n.channel.schemaName.toLowerCase().includes(i);n.element.hidden=s,s||(e+=1)}const t=[...Xn.values()].filter(n=>!n.gone).length;aR.textContent=i?`${e} of ${Xn.size}`:`${t}${t!==Xn.size?` (and ${Xn.size-t} gone)`:""}`}function uR(){Wr.channels();const i=new Map;for(const t of et.channels.values())i.has(t.topic)||i.set(t.topic,t);for(const[t,n]of i){let s=Xn.get(t);s||(s=cR(n),Xn.set(t,s)),s.channel=n,s.type.textContent=n.schemaName}for(const t of Xn.values())t.gone=!i.has(t.topic),t.element.classList.toggle("gone",t.gone);const e=[...Xn.values()].sort((t,n)=>t.topic.localeCompare(n.topic));e.some((t,n)=>rm.children[n]!==t.element)&&rm.replaceChildren(...e.map(t=>t.element)),oR.replaceChildren(...e.map(t=>new Option(t.topic))),Sg(),iR(),hg.textContent=`${i.size} topics · ${et.services.size} services`}et.onChannels=uR;_g.addEventListener("input",Sg);window.setInterval(()=>{if(!li.hidden&&!_r("topics"))for(const i of Xn.values())i.element.hidden||yg(i)},lR);const dR=He("#publish-topic"),fR=He("#publish-body"),zi=He("#publish-note");let Mg="";et.onRefused=(i,e)=>{i===Mg&&(zi.dataset.bad="true",zi.textContent=`refused by the bridge: ${e}`)};He("#publish").addEventListener("submit",i=>{i.preventDefault();const e=dR.value.trim();if(zi.dataset.bad="true",!e){zi.textContent="a topic first";return}let t;try{t=JSON.parse(fR.value)}catch(n){zi.textContent=`not JSON: ${n instanceof Error?n.message:String(n)}`;return}try{et.publish(e,t),Mg=e,zi.dataset.bad="false",zi.textContent=`sent on ${e} at ${lg()}`,zi.title="The bridge acknowledges nothing it takes: a refusal from it shows here."}catch(n){zi.textContent=n instanceof Error?n.message:String(n)}});const Is=He("#call-service"),Zl=He("#call-body"),ss=He("#call-note"),Zo=He("#call-reply"),pR={"voice/say":{text:"Hello from Mirror"},"body/mood":{gesture:"nod"},"body/gaze":{},"actions/call":{op:"call",name:"",args:{}},"skills/call":{op:"call",name:"",args:{}},"think/fast":{prompt:"A warm one-line hello"},"think/slow":{task:"Check tomorrow's weather"},"lamp/socket":{path:"/run/…sock",line:{}}};let Sd=!1;Zl.addEventListener("input",()=>{Sd=!0});const wg=i=>JSON.stringify(pR[i]??(/echo/.test(i)?{hello:"mirror"}:{}),null,1).replace(/\n\s*/g," ");let si="";Is.addEventListener("change",()=>{Is.value&&(si=Is.value,Sd||(Zl.value=wg(si)),Eg())});const Tg=Hg(et);function Eg(){Tg(pn);const i=[...new Set([...et.services.values()].map(n=>n.name))].sort();!si&&i.length&&(si=i[0],Sd||(Zl.value=wg(si)));const e=si!==""&&!i.includes(si),t=[...e?[new Option(`${si} (not advertised)`,"")]:[],...i.map(n=>new Option(n,n))];t.map(n=>n.text).join(`
`)!==[...Is.options].map(n=>n.text).join(`
`)&&Is.replaceChildren(...t),Is.value=e?"":si,hg.textContent=`${new Set([...et.channels.values()].map(n=>n.topic)).size} topics · ${et.services.size} services`}et.onServices=()=>{Eg(),dg()};const _u=LA(et,xn.id);He("#call").addEventListener("submit",i=>{i.preventDefault();const e=Is.value;if(ss.dataset.bad="true",!e){ss.textContent=si?`${si} is not advertised now: nothing was called`:"the lamp offers no services yet";return}let t;try{t=JSON.parse(Zl.value||"{}")}catch(s){ss.textContent=`not JSON: ${s instanceof Error?s.message:String(s)}`;return}const n=performance.now();ss.dataset.bad="false",ss.textContent=`calling ${e}…`,Zo.classList.remove("bad"),et.call(e,t).then(s=>{ss.textContent=`${e} replied in ${Math.round(performance.now()-n)} ms`,Zo.textContent=typeof s=="string"?s:JSON.stringify(zl(s),null,2)},s=>{ss.dataset.bad="true",ss.textContent=`${e} failed after ${Math.round(performance.now()-n)} ms`,Zo.classList.add("bad"),Zo.textContent=s instanceof Error?s.message:String(s)})});window.mirror={ready:Fl,drawn:()=>Nt?.drawn()??[],said:()=>Nt?.said()??[],soundBlocks:()=>_n.blocks,link:et,listening:()=>({phase:rn.phase,topic:rn.topic,note:rn.note,lost:_n.lost,blocks:_n.blocks,cancelled:_n.cancelled,pending:_n.pending,sequence:_n.header?.sequence??null,level:_n.levelAt()}),Player:rg,ring:()=>Nt?.ringNow()??[]};Kg(et,Jl,Yl);export{Nh as $,$h as A,oi as B,Be as C,au as D,S0 as E,td as F,Kn as G,A0 as H,yl as I,eu as J,Zh as K,M0 as L,Sn as M,ls as N,Qh as O,Jn as P,ll as Q,Wl as R,Kv as S,B_ as T,rl as U,re as V,al as W,Bh as X,Fh as Y,Ih as Z,xl as _,$n as a,Dh as a0,Ph as a1,Lh as a2,qm as a3,Ou as a4,ks as a5,jn as a6,En as a7,$t as a8,Vm as a9,Hm as aa,Ba as ab,An as ac,Bs as ad,lv as ae,Bm as af,zt as ag,Th as ah,Ch as ai,Jh as aj,V0 as ak,nw as al,D as am,Ct as an,ds as ao,Qn as ap,Wa as aq,C0 as b,Vl as c,$l as d,Ot as e,Zn as f,Qu as g,ed as h,ja as i,fs as j,ht as k,id as l,c0 as m,Wt as n,Un as o,ut as p,Hs as q,hm as r,gR as s,mR as t,h0 as u,Bt as v,ri as w,Cn as x,Rh as y,Ah as z};
