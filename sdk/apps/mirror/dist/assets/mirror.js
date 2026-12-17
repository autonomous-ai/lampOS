(function(){const e=document.createElement("link").relList;if(e&&e.supports&&e.supports("modulepreload"))return;for(const s of document.querySelectorAll('link[rel="modulepreload"]'))n(s);new MutationObserver(s=>{for(const a of s)if(a.type==="childList")for(const r of a.addedNodes)r.tagName==="LINK"&&r.rel==="modulepreload"&&n(r)}).observe(document,{childList:!0,subtree:!0});function t(s){const a={};return s.integrity&&(a.integrity=s.integrity),s.referrerPolicy&&(a.referrerPolicy=s.referrerPolicy),s.crossOrigin==="use-credentials"?a.credentials="include":s.crossOrigin==="anonymous"?a.credentials="omit":a.credentials="same-origin",a}function n(s){if(s.ep)return;s.ep=!0;const a=t(s);fetch(s.href,a)}})();function Fl(i){try{return localStorage.getItem("mirror."+i)!=="closed"}catch{return!0}}const as={camera:Fl("camera"),mic:Fl("mic"),speaker:Fl("speaker")};let Sa="simulated";const Xt={get camera(){return Sa==="simulated"||as.camera},get mic(){return Sa==="simulated"||as.mic},get speaker(){return as.speaker}};function Fc(i){i!==Sa&&(Sa=i,Ko("camera"),Ko("mic"))}let gi;function Ko(i){gi&&(i==="mic"?Sa==="live"&&Xt.mic?gi.startMic():gi.discardMic():i==="camera"?gi.setCamera(Sa==="live"&&Xt.camera):gi.setSpeaker(Xt.speaker))}function au(i){if(gi!==i){gi?.discardMic(),gi?.setCamera(!1),gi?.setSpeaker(!1),gi=i;for(const e of["camera","mic","speaker"])Ko(e)}}function U0(i){for(const e of document.querySelectorAll("#devices [data-device]")){const t=e.dataset.device,n=e.getAttribute("aria-label"),s=()=>{e.setAttribute("aria-pressed",String(as[t])),e.title=n+(as[t]?" enabled":" muted")+" in Mirror"};e.onclick=()=>{as[t]=!as[t];try{localStorage.setItem("mirror."+t,as[t]?"open":"closed")}catch{}Ko(t),s(),i(t)},s()}}const Ul=i=>`${i} s`;function O0(i,e){const t=`between ${Ul(i.from??0)} and ${Ul(i.to??i.at??e)}`;if(i.same)return`At the end, ${i.same.join(" and ")} should match.`;if(i.never)return`Nothing on ${i.never.join(" or ")} ${t}.`;const n=Array.isArray(i.topic)?i.topic.join(" or "):i.topic,s=Object.entries(i.is??{}).map(([r,o])=>`${r} ${o}`).join(", ");let a=`Expected ${n}${s?" with "+s:""} ${t}`;if(i.hold&&(a+=`, held until ${Ul(i.hold)}`),i.question&&(a+=", ending with a question mark"),i.count){const[r,o]=i.count;a+=r===o?`, exactly ${r} time${r===1?"":"s"}`:`, ${r} to ${o} times`}return i.windows&&(a+=`, in at least ${i.minimum??1} of ${i.windows.length} moments`),a+"."}function k0(i,e,t){const n=new Map;return i.forEach((s,a)=>{const r=e[a]?.status??"pending",o=s.group||s.say,l=n.get(o)??{say:o,status:"met",hint:""};r==="missed"&&l.status!=="missed"?(l.status="missed",l.hint=s.hint||O0(s,t)):r==="pending"&&l.status==="met"&&(l.status="pending"),n.set(o,l)}),[...n.values()]}const B0=new Set(["walks","sits","stands","looks","types","leans","leaves","waves","drinks","nods","claps","knocks","laughs","yawns","pats"]),z0=/^(?:screen|sound|air|door|shot|if|event|Clock x1)$|^[\w-]+(?:\/[\w-]+)+(?: |$)/;function G0(i){return z0.test(i)||i.startsWith("Clock x")?"":i.replace(/^You says?: /,"You: ").replace(/^You (stretch|push)es\b/,"You $1").replace(/^You (\w+)\b/,(e,t)=>B0.has(t)?"You "+t.slice(0,-1):e)}function ru(i){return i.match(/^.+? says?: (.+)$/)?.[1]}function H0(i,e){const t=e.filter(r=>r.lang.startsWith("en")),n=t.filter(r=>r.localService),s=n.length?n:t.length?t:e;let a=0;for(const r of i)a=a*31+r.charCodeAt(0)>>>0;return s.length?s[a%s.length]:void 0}function ou(i){const e=i.filter(t=>t.status==="met").length;return{met:e,total:i.length,all:!!i.length&&e===i.length}}const lu=i=>Math.floor(i/60)+":"+String(Math.floor(i%60)).padStart(2,"0");function Ei(i,e,t=""){const n=document.createElement("button");return n.type="button",n.textContent=i,n.className=t,n.onclick=e,n}function V0(i){const e=document.createElement("section");e.id="moments",e.hidden=!0,e.setAttribute("aria-label","Moments"),e.innerHTML=`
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
    </div>`,document.body.append(e);const t=ne=>e.querySelector(ne),n=t(".pill"),s=t(".player"),a=t(".card"),r=t(".bar"),[o,l,c]=r.querySelectorAll("button"),[h,d]=r.querySelectorAll("select"),u=t("progress"),f=t(".clock"),g=t(".room-time"),b=t(".live"),m=t(".caption"),p=t(".starter");let x,y,v="",S="",T="",_=!1,M="",D="";const A=new Map;let R="program";const L=new Map;let F,C;const k=()=>x?.moments.find(ne=>ne.name===v),z=()=>!!y&&y.scene===x?.name&&!!v&&y.moment===v;function H(ne){n.hidden=ne,n.setAttribute("aria-expanded",String(ne)),s.hidden=!ne}n.onclick=()=>{H(!0),h.focus()},c.onclick=()=>{H(!1),n.focus()};function J(){return!z()||!y?"before":y.playing?"playing":y.elapsed_s>=y.duration_s&&y.run?"after":"before"}function G(){const ne=k(),ie=ne?.goals??[],ae=z()?y.goals:[];return k0(ie,ae,ne?.lasts??y?.duration_s??0)}async function j(){const ne=k();if(!ne?.starter)return;const ie=ne.starter.join(`
`)+`
`;p.hidden=!1,p.querySelector("code").textContent=ie;const ae=p.querySelector(".note");try{await navigator.clipboard.writeText(ie),ae.textContent=`Copied. Save it as ${ne.name.replace(/-/g,"_")}.py, run it, then press Try my program.`}catch{ae.textContent="Select the code to copy it. Run it, then press Try my program."}}function ee(){const ne=k(),ie=y&&L.get(y.run),{met:ae,total:Fe}=ou(G()),De={moment:v,title:ne?.title??v,score:`${ae}/${Fe}`,since:ie?.since,until:ie?.until??performance.now()},He=new CustomEvent("mirror:clip",{cancelable:!0,detail:De});window.dispatchEvent(He)&&he()?.click()}const he=()=>document.querySelector("#clip:enabled, #download:enabled");function re(){const ne=k(),ie=J(),ae=G(),{met:Fe,total:De,all:He}=ou(ae),Ve=z()?A.get(y.run)??"program":R,lt=!!he()||!!document.querySelector("#clip, #download"),je=JSON.stringify([v,ie,ae,Ve,lt,x?.name]);if(a.hidden=!ne||ie==="playing",je===M||(M=je,!ne))return;a.dataset.phase=ie,a.querySelector("h2").textContent=ne.title,a.querySelector(".story").textContent=ne.story||ne.promise||"";const an=a.querySelector(".lead"),Et=a.querySelector(".goals"),Gt=a.querySelector(".actions"),Ht=a.querySelector(".note"),Vt=!!ne.example;if(ie==="after"){an.textContent=(Ve==="example"?"The example: ":"")+`${Fe} of ${De} ✓`+(He?" Nice!":""),Et.replaceChildren(...ae.map(Mt=>{const ht=document.createElement("li");if(ht.dataset.status=Mt.status,ht.textContent=(Mt.status==="met"?"✓ ":"○ ")+Mt.say,Mt.status!=="met"&&Mt.hint){const ft=document.createElement("small");ft.textContent=Mt.hint,ht.append(ft)}return ht}));const B=Ve==="example"?[Ei("▶ Try my program",()=>_e("program"),"primary"),Ei("↺ Watch again",()=>_e("example"))]:[Ei("↺ Try again",()=>_e("program"),"primary"),...Vt&&!He?[Ei("▶ Watch the example",()=>_e("example"))]:[]];lt&&B.push(Ei("🎬 Clip",ee)),ne.starter&&!He&&B.push(Ei("</> Starter code",()=>void j())),Gt.replaceChildren(...B),Ht.textContent=Ve==="example"?"Now run your own program and try it.":""}else an.textContent=ae.length?"Your robot should:":"",Et.replaceChildren(...ae.map(B=>{const Mt=document.createElement("li");return Mt.textContent=B.say,Mt})),Gt.replaceChildren(...Vt?[Ei("▶ Watch the example",()=>_e("example"))]:[],Ei("▶ Try my program",()=>_e("program"),"primary"),...ne.starter?[Ei("</> Starter code",()=>void j())]:[]),Ht.textContent="Start your program first, so it is listening when the moment begins."}function V(){const ne=J()==="playing"?G():[],ie=JSON.stringify(ne.map(ae=>ae.status==="met"));ie!==D&&(D=ie,b.replaceChildren(...ne.map(ae=>{const Fe=document.createElement("li"),De=ae.status==="met";return Fe.dataset.status=De?"met":"open",Fe.textContent=(De?"✓ ":"○ ")+ae.say,Fe.ariaLabel=ae.say+(De?", done":", not yet"),Fe})))}function se(){if(e.hidden=!x?.moments.length||!y||y.scene!==x.name,e.hidden)return;v&&!k()&&(v=""),h.value!==v&&(h.value=v);const ne=J(),ie=z()?y:void 0,ae=ie?.playing&&!ie.paused;o.textContent=ae?"Ⅱ":"▶",o.ariaLabel=o.title=ae?"Pause":ie?.paused?"Resume":v?"Try my program":"Play",l.disabled=!ie;const Fe=ie?.duration_s??k()?.lasts??0,De=ie?.elapsed_s??0;u.max=Fe||1,u.value=De,f.textContent=lu(De)+" / "+lu(Fe),g.hidden=ne!=="playing",s.dataset.phase=ne;const He=ne==="playing"&&A.get(ie.run)==="example"?"Example · ":"",Ve=S||(ne==="playing"?He+T:"");m.textContent!==Ve&&(m.textContent=Ve),m.classList.toggle("heard",_&&!S&&ne==="playing"),re(),V()}function me(){C&&window.speechSynthesis.cancel(),C=void 0}function we(ne){const ie=y?.run!==ne.run||y?.scene!==ne.scene,ae=ie||y?.step!==ne.step,Fe=y;if(y=ne,ie&&(me(),S="",p.hidden=!0,ne.moment&&(v=ne.moment,H(!0)),T=k()?.story??"",_=!1,ne.playing&&L.set(ne.run,{since:performance.now()})),Fe?.playing&&!ne.playing&&!ie){const je=L.get(ne.run);je&&(je.until=performance.now())}if(ae&&ne.caption){const je=G0(ne.caption);je&&(T=je,_=!!ru(ne.caption))}if(ne.moment&&d.value!==String(ne.speed)){if(d.querySelector("[data-external]")?.remove(),![1,2,4].includes(ne.speed)){const je=new Option(ne.speed+"×",String(ne.speed));je.dataset.external="",d.add(je)}d.value=String(ne.speed)}if(se(),!Xt.speaker||e.hidden||!z()||!ne.playing||ne.paused)return me();if(!ae||!ne.people?.some(je=>je.speaking)||!window.speechSynthesis)return;const De=ru(ne.caption??"");if(!De)return;me();const He=new SpeechSynthesisUtterance(De),Ve=ne.people.find(je=>je.speaking),lt=H0(Ve?.id??Ve?.name??"you",window.speechSynthesis.getVoices());lt&&(He.voice=lt,He.lang=lt.lang),He.rate=Math.min(2,ne.speed),He.onend=He.onerror=()=>{C===He&&(C=void 0)},C=He,window.speechSynthesis.speak(He)}async function le(ne){if(r.disabled)return;const ie=F;r.disabled=!0,a.inert=!0,S="";try{const ae=await i.call("sim/play",ne);typeof ae?.run=="number"&&"moment"in ne&&A.set(ae.run,ne.example?"example":"program")}catch(ae){ie===F&&(S=ae instanceof Error?ae.message:String(ae))}finally{ie===F&&(r.disabled=!1,a.inert=!1,M="",se())}}function _e(ne=R){const ie=v||x?.moments[0]?.name;if(!ie)return;v=ie,R=ne;const ae={moment:ie,speed:Number(d.value)||1};ne==="example"&&(ae.example=!0),le(ae)}return h.onchange=()=>{v=h.value,p.hidden=!0,R="program",(!v||y?.playing)&&le({stop:!0}),v||H(!1),M="",se()},o.onclick=()=>z()&&y?.playing?void le({pause:!y.paused}):_e(),l.onclick=()=>_e(z()?A.get(y.run)??"program":R),d.onchange=()=>{z()&&y?.playing&&_e(A.get(y.run)??"program")},(ne=!1)=>{ne&&y?.moment&&i.state.phase==="open"&&i.call("sim/play",{stop:!0}).catch(()=>{});const ie=!ne&&[...i.services.values()].some(He=>He.name==="sim/play");if(ie===!!F)return;if(!ie){F?.(),F=void 0,me(),y=x=void 0,r.disabled=!1,a.inert=!1,e.hidden=!0;return}const ae=i.subscribe("sim/scene",He=>{const Ve=He;x=typeof Ve?.name=="string"&&Array.isArray(Ve.moments)?Ve:void 0,h.replaceChildren(new Option("None: just the room",""),...(x?.moments??[]).map(lt=>new Option(lt.title,lt.name))),M="",se()}),Fe=i.subscribe("sim/stage",He=>{const Ve=He;typeof Ve?.scene=="string"&&Array.isArray(Ve.goals)&&we(Ve)}),De=i.subscribe("sim/clock",He=>{const{time:Ve,rate:lt}=He;if(typeof Ve!="string")return;const je=typeof lt=="number"&&y?.speed?Math.round(lt/y.speed):1;g.textContent=Ve.replace(/^0/,"")+(je>1?` ⏩ ×${je}`:"")});F=()=>{ae(),Fe(),De()}}}var jh=(i,e,t)=>{if(!e.has(i))throw TypeError("Cannot "+t)},O=(i,e,t)=>(jh(i,e,"read from private field"),t?t.call(i):e.get(i)),et=(i,e,t)=>{if(e.has(i))throw TypeError("Cannot add the same private member more than once");e instanceof WeakSet?e.add(i):e.set(i,t)},nn=(i,e,t,n)=>(jh(i,e,"write to private field"),e.set(i,t),t),W0=(i,e,t,n)=>({set _(s){nn(i,e,s)},get _(){return O(i,e,n)}}),ot=(i,e,t)=>(jh(i,e,"access private method"),t),ct=new Uint8Array(8),yi=new DataView(ct.buffer),qt=i=>[(i%256+256)%256],gt=i=>(yi.setUint16(0,i,!1),[ct[0],ct[1]]),q0=i=>(yi.setInt16(0,i,!1),[ct[0],ct[1]]),wp=i=>(yi.setUint32(0,i,!1),[ct[1],ct[2],ct[3]]),Ae=i=>(yi.setUint32(0,i,!1),[ct[0],ct[1],ct[2],ct[3]]),X0=i=>(yi.setInt32(0,i,!1),[ct[0],ct[1],ct[2],ct[3]]),Is=i=>(yi.setUint32(0,Math.floor(i/2**32),!1),yi.setUint32(4,i,!1),[ct[0],ct[1],ct[2],ct[3],ct[4],ct[5],ct[6],ct[7]]),Kh=i=>(yi.setInt16(0,2**8*i,!1),[ct[0],ct[1]]),pi=i=>(yi.setInt32(0,2**16*i,!1),[ct[0],ct[1],ct[2],ct[3]]),Ol=i=>(yi.setInt32(0,2**30*i,!1),[ct[0],ct[1],ct[2],ct[3]]),Hn=(i,e=!1)=>{let t=Array(i.length).fill(null).map((n,s)=>i.charCodeAt(s));return e&&t.push(0),t},$o=i=>i&&i[i.length-1],$h=i=>{let e;for(let t of i)(!e||t.presentationTimestamp>e.presentationTimestamp)&&(e=t);return e},vi=(i,e,t=!0)=>{let n=i*e;return t?Math.round(n):n},Tp=i=>{let e=i*(Math.PI/180),t=Math.cos(e),n=Math.sin(e);return[t,n,0,-n,t,0,0,0,1]},Ep=Tp(0),Ap=i=>[pi(i[0]),pi(i[1]),Ol(i[2]),pi(i[3]),pi(i[4]),Ol(i[5]),pi(i[6]),pi(i[7]),Ol(i[8])],or=i=>!i||typeof i!="object"?i:Array.isArray(i)?i.map(or):Object.fromEntries(Object.entries(i).map(([e,t])=>[e,or(t)])),Ma=i=>i>=0&&i<2**32,zt=(i,e,t)=>({type:i,contents:e&&new Uint8Array(e.flat(10)),children:t}),Rt=(i,e,t,n,s)=>zt(i,[qt(e),wp(t),n??[]],s),j0=i=>{let e=512;return i.fragmented?zt("ftyp",[Hn("iso5"),Ae(e),Hn("iso5"),Hn("iso6"),Hn("mp41")]):zt("ftyp",[Hn("isom"),Ae(e),Hn("isom"),i.holdsAvc?Hn("avc1"):[],Hn("mp41")])},Uc=i=>({type:"mdat",largeSize:i}),K0=i=>({type:"free",size:i}),No=(i,e,t=!1)=>zt("moov",null,[$0(e,i),...i.map(n=>Y0(n,e)),t?Ag(i):null]),$0=(i,e)=>{let t=vi(Math.max(0,...e.filter(r=>r.samples.length>0).map(r=>{const o=$h(r.samples);return o.presentationTimestamp+o.duration})),Bc),n=Math.max(...e.map(r=>r.id))+1,s=!Ma(i)||!Ma(t),a=s?Is:Ae;return Rt("mvhd",+s,0,[a(i),a(i),Ae(Bc),a(t),pi(1),Kh(1),Array(10).fill(0),Ap(Ep),Array(24).fill(0),Ae(n)])},Y0=(i,e)=>zt("trak",null,[J0(i,e),Z0(i,e)]),J0=(i,e)=>{let t=$h(i.samples),n=vi(t?t.presentationTimestamp+t.duration:0,Bc),s=!Ma(e)||!Ma(n),a=s?Is:Ae,r;return i.info.type==="video"?r=typeof i.info.rotation=="number"?Tp(i.info.rotation):i.info.rotation:r=Ep,Rt("tkhd",+s,3,[a(e),a(e),Ae(i.id),Ae(0),a(n),Array(8).fill(0),gt(0),gt(0),Kh(i.info.type==="audio"?1:0),gt(0),Ap(r),pi(i.info.type==="video"?i.info.width:0),pi(i.info.type==="video"?i.info.height:0)])},Z0=(i,e)=>zt("mdia",null,[Q0(i,e),eg(i.info.type==="video"?"vide":"soun"),tg(i)]),Q0=(i,e)=>{let t=$h(i.samples),n=vi(t?t.presentationTimestamp+t.duration:0,i.timescale),s=!Ma(e)||!Ma(n),a=s?Is:Ae;return Rt("mdhd",+s,0,[a(e),a(e),Ae(i.timescale),a(n),gt(21956),gt(0)])},eg=i=>Rt("hdlr",0,0,[Hn("mhlr"),Hn(i),Ae(0),Ae(0),Ae(0),Hn("mp4-muxer-hdlr",!0)]),tg=i=>zt("minf",null,[i.info.type==="video"?ng():ig(),sg(),og(i)]),ng=()=>Rt("vmhd",0,1,[gt(0),gt(0),gt(0),gt(0)]),ig=()=>Rt("smhd",0,0,[gt(0),gt(0)]),sg=()=>zt("dinf",null,[ag()]),ag=()=>Rt("dref",0,0,[Ae(1)],[rg()]),rg=()=>Rt("url ",0,1),og=i=>{const e=i.compositionTimeOffsetTable.length>1||i.compositionTimeOffsetTable.some(t=>t.sampleCompositionTimeOffset!==0);return zt("stbl",null,[lg(i),yg(i),Sg(i),Mg(i),wg(i),Tg(i),e?Eg(i):null])},lg=i=>Rt("stsd",0,0,[Ae(1)],[i.info.type==="video"?cg(Og[i.info.codec],i):_g(Bg[i.info.codec],i)]),cg=(i,e)=>zt(i,[Array(6).fill(0),gt(1),gt(0),gt(0),Array(12).fill(0),gt(e.info.width),gt(e.info.height),Ae(4718592),Ae(4718592),Ae(0),gt(1),Array(32).fill(0),gt(24),q0(65535)],[kg[e.info.codec](e),e.info.decoderConfig.colorSpace?fg(e):null]),hg={bt709:1,bt470bg:5,smpte170m:6},dg={bt709:1,smpte170m:6,"iec61966-2-1":13},ug={rgb:0,bt709:1,bt470bg:5,smpte170m:6},fg=i=>zt("colr",[Hn("nclx"),gt(hg[i.info.decoderConfig.colorSpace.primaries]),gt(dg[i.info.decoderConfig.colorSpace.transfer]),gt(ug[i.info.decoderConfig.colorSpace.matrix]),qt((i.info.decoderConfig.colorSpace.fullRange?1:0)<<7)]),pg=i=>i.info.decoderConfig&&zt("avcC",[...new Uint8Array(i.info.decoderConfig.description)]),mg=i=>i.info.decoderConfig&&zt("hvcC",[...new Uint8Array(i.info.decoderConfig.description)]),gg=i=>{if(!i.info.decoderConfig)return null;let e=i.info.decoderConfig;if(!e.colorSpace)throw new Error("'colorSpace' is required in the decoder config for VP9.");let t=e.codec.split("."),n=Number(t[1]),s=Number(t[2]),o=(Number(t[3])<<4)+(0<<1)+Number(e.colorSpace.fullRange);return Rt("vpcC",1,0,[qt(n),qt(s),qt(o),qt(2),qt(2),qt(2),gt(0)])},bg=()=>{let t=(1<<7)+1;return zt("av1C",[t,0,0,0])},_g=(i,e)=>zt(i,[Array(6).fill(0),gt(1),gt(0),gt(0),Ae(0),gt(e.info.numberOfChannels),gt(16),gt(0),gt(0),pi(e.info.sampleRate)],[zg[e.info.codec](e)]),vg=i=>{let e=new Uint8Array(i.info.decoderConfig.description);return Rt("esds",0,0,[Ae(58753152),qt(32+e.byteLength),gt(1),qt(0),Ae(75530368),qt(18+e.byteLength),qt(64),qt(21),wp(0),Ae(130071),Ae(130071),Ae(92307584),qt(e.byteLength),...e,Ae(109084800),qt(1),qt(2)])},xg=i=>{let e=3840,t=0;const n=i.info.decoderConfig?.description;if(n){if(n.byteLength<18)throw new TypeError("Invalid decoder description provided for Opus; must be at least 18 bytes long.");const s=ArrayBuffer.isView(n)?new DataView(n.buffer,n.byteOffset,n.byteLength):new DataView(n);e=s.getUint16(10,!0),t=s.getInt16(14,!0)}return zt("dOps",[qt(0),qt(i.info.numberOfChannels),gt(e),Ae(i.info.sampleRate),Kh(t),qt(0)])},yg=i=>Rt("stts",0,0,[Ae(i.timeToSampleTable.length),i.timeToSampleTable.map(e=>[Ae(e.sampleCount),Ae(e.sampleDelta)])]),Sg=i=>{if(i.samples.every(t=>t.type==="key"))return null;let e=[...i.samples.entries()].filter(([,t])=>t.type==="key");return Rt("stss",0,0,[Ae(e.length),e.map(([t])=>Ae(t+1))])},Mg=i=>Rt("stsc",0,0,[Ae(i.compactlyCodedChunkTable.length),i.compactlyCodedChunkTable.map(e=>[Ae(e.firstChunk),Ae(e.samplesPerChunk),Ae(1)])]),wg=i=>Rt("stsz",0,0,[Ae(0),Ae(i.samples.length),i.samples.map(e=>Ae(e.size))]),Tg=i=>i.finalizedChunks.length>0&&$o(i.finalizedChunks).offset>=2**32?Rt("co64",0,0,[Ae(i.finalizedChunks.length),i.finalizedChunks.map(e=>Is(e.offset))]):Rt("stco",0,0,[Ae(i.finalizedChunks.length),i.finalizedChunks.map(e=>Ae(e.offset))]),Eg=i=>Rt("ctts",0,0,[Ae(i.compositionTimeOffsetTable.length),i.compositionTimeOffsetTable.map(e=>[Ae(e.sampleCount),Ae(e.sampleCompositionTimeOffset)])]),Ag=i=>zt("mvex",null,i.map(Rg)),Rg=i=>Rt("trex",0,0,[Ae(i.id),Ae(1),Ae(0),Ae(0),Ae(0)]),cu=(i,e)=>zt("moof",null,[Cg(i),...e.map(Pg)]),Cg=i=>Rt("mfhd",0,0,[Ae(i)]),Rp=i=>{let e=0,t=0,n=0,s=0,a=i.type==="delta";return t|=+a,a?e|=1:e|=2,e<<24|t<<16|n<<8|s},Pg=i=>zt("traf",null,[Dg(i),Lg(i),Ig(i)]),Dg=i=>{let e=0;e|=8,e|=16,e|=32,e|=131072;let t=i.currentChunk.samples[1]??i.currentChunk.samples[0],n={duration:t.timescaleUnitsToNextSample,size:t.size,flags:Rp(t)};return Rt("tfhd",0,e,[Ae(i.id),Ae(n.duration),Ae(n.size),Ae(n.flags)])},Lg=i=>Rt("tfdt",1,0,[Is(vi(i.currentChunk.startTimestamp,i.timescale))]),Ig=i=>{let e=i.currentChunk.samples.map(b=>b.timescaleUnitsToNextSample),t=i.currentChunk.samples.map(b=>b.size),n=i.currentChunk.samples.map(Rp),s=i.currentChunk.samples.map(b=>vi(b.presentationTimestamp-b.decodeTimestamp,i.timescale)),a=new Set(e),r=new Set(t),o=new Set(n),l=new Set(s),c=o.size===2&&n[0]!==n[1],h=a.size>1,d=r.size>1,u=!c&&o.size>1,f=l.size>1||[...l].some(b=>b!==0),g=0;return g|=1,g|=4*+c,g|=256*+h,g|=512*+d,g|=1024*+u,g|=2048*+f,Rt("trun",1,g,[Ae(i.currentChunk.samples.length),Ae(i.currentChunk.offset-i.currentChunk.moofOffset||0),c?Ae(n[0]):[],i.currentChunk.samples.map((b,m)=>[h?Ae(e[m]):[],d?Ae(t[m]):[],u?Ae(n[m]):[],f?X0(s[m]):[]])])},Ng=i=>zt("mfra",null,[...i.map(Fg),Ug()]),Fg=(i,e)=>Rt("tfra",1,0,[Ae(i.id),Ae(63),Ae(i.finalizedChunks.length),i.finalizedChunks.map(n=>[Is(vi(n.startTimestamp,i.timescale)),Is(n.moofOffset),Ae(e+1),Ae(1),Ae(1)])]),Ug=()=>Rt("mfro",0,0,[Ae(0)]),Og={avc:"avc1",hevc:"hvc1",vp9:"vp09",av1:"av01"},kg={avc:pg,hevc:mg,vp9:gg,av1:bg},Bg={aac:"mp4a",opus:"Opus"},zg={aac:vg,opus:xg},yl=class{},Cp=class extends yl{constructor(){super(...arguments),this.buffer=null}},Pp=class extends yl{constructor(i){if(super(),this.options=i,typeof i!="object")throw new TypeError("StreamTarget requires an options object to be passed to its constructor.");if(i.onData){if(typeof i.onData!="function")throw new TypeError("options.onData, when provided, must be a function.");if(i.onData.length<2)throw new TypeError("options.onData, when provided, must be a function that takes in at least two arguments (data and position). Ignoring the position argument, which specifies the byte offset at which the data is to be written, can lead to broken outputs.")}if(i.chunked!==void 0&&typeof i.chunked!="boolean")throw new TypeError("options.chunked, when provided, must be a boolean.");if(i.chunkSize!==void 0&&(!Number.isInteger(i.chunkSize)||i.chunkSize<1024))throw new TypeError("options.chunkSize, when provided, must be an integer and not smaller than 1024.")}},Gg=class extends yl{constructor(i,e){if(super(),this.stream=i,this.options=e,!(i instanceof FileSystemWritableFileStream))throw new TypeError("FileSystemWritableFileStreamTarget requires a FileSystemWritableFileStream instance.");if(e!==void 0&&typeof e!="object")throw new TypeError("FileSystemWritableFileStreamTarget's options, when provided, must be an object.");if(e&&e.chunkSize!==void 0&&(!Number.isInteger(e.chunkSize)||e.chunkSize<=0))throw new TypeError("options.chunkSize, when provided, must be a positive integer")}},Ss,la,Dp=class{constructor(){this.pos=0,et(this,Ss,new Uint8Array(8)),et(this,la,new DataView(O(this,Ss).buffer)),this.offsets=new WeakMap}seek(i){this.pos=i}writeU32(i){O(this,la).setUint32(0,i,!1),this.write(O(this,Ss).subarray(0,4))}writeU64(i){O(this,la).setUint32(0,Math.floor(i/2**32),!1),O(this,la).setUint32(4,i,!1),this.write(O(this,Ss).subarray(0,8))}writeAscii(i){for(let e=0;e<i.length;e++)O(this,la).setUint8(e%8,i.charCodeAt(e)),e%8===7&&this.write(O(this,Ss));i.length%8!==0&&this.write(O(this,Ss).subarray(0,i.length%8))}writeBox(i){if(this.offsets.set(i,this.pos),i.contents&&!i.children)this.writeBoxHeader(i,i.size??i.contents.byteLength+8),this.write(i.contents);else{let e=this.pos;if(this.writeBoxHeader(i,0),i.contents&&this.write(i.contents),i.children)for(let s of i.children)s&&this.writeBox(s);let t=this.pos,n=i.size??t-e;this.seek(e),this.writeBoxHeader(i,n),this.seek(t)}}writeBoxHeader(i,e){this.writeU32(i.largeSize?1:e),this.writeAscii(i.type),i.largeSize&&this.writeU64(e)}measureBoxHeader(i){return 8+(i.largeSize?8:0)}patchBox(i){let e=this.pos;this.seek(this.offsets.get(i)),this.writeBox(i),this.seek(e)}measureBox(i){if(i.contents&&!i.children)return this.measureBoxHeader(i)+i.contents.byteLength;{let e=this.measureBoxHeader(i);if(i.contents&&(e+=i.contents.byteLength),i.children)for(let t of i.children)t&&(e+=this.measureBox(t));return e}}};Ss=new WeakMap;la=new WeakMap;var Fo,Cs,xr,er,Uo,Oc,Hg=class extends Dp{constructor(i){super(),et(this,Uo),et(this,Fo,void 0),et(this,Cs,new ArrayBuffer(2**16)),et(this,xr,new Uint8Array(O(this,Cs))),et(this,er,0),nn(this,Fo,i)}write(i){ot(this,Uo,Oc).call(this,this.pos+i.byteLength),O(this,xr).set(i,this.pos),this.pos+=i.byteLength,nn(this,er,Math.max(O(this,er),this.pos))}finalize(){ot(this,Uo,Oc).call(this,this.pos),O(this,Fo).buffer=O(this,Cs).slice(0,Math.max(O(this,er),this.pos))}};Fo=new WeakMap;Cs=new WeakMap;xr=new WeakMap;er=new WeakMap;Uo=new WeakSet;Oc=function(i){let e=O(this,Cs).byteLength;for(;e<i;)e*=2;if(e===O(this,Cs).byteLength)return;let t=new ArrayBuffer(e),n=new Uint8Array(t);n.set(O(this,xr),0),nn(this,Cs,t),nn(this,xr,n)};var Vg=2**24,Wg=2,lr,Ms,tr,Wi,In,Yo,kc,Yh,Lp,Jh,Ip,cr,Jo,Zh=class extends Dp{constructor(i){super(),et(this,Yo),et(this,Yh),et(this,Jh),et(this,cr),et(this,lr,void 0),et(this,Ms,[]),et(this,tr,void 0),et(this,Wi,void 0),et(this,In,[]),nn(this,lr,i),nn(this,tr,i.options?.chunked??!1),nn(this,Wi,i.options?.chunkSize??Vg)}write(i){O(this,Ms).push({data:i.slice(),start:this.pos}),this.pos+=i.byteLength}flush(){if(O(this,Ms).length===0)return;let i=[],e=[...O(this,Ms)].sort((t,n)=>t.start-n.start);i.push({start:e[0].start,size:e[0].data.byteLength});for(let t=1;t<e.length;t++){let n=i[i.length-1],s=e[t];s.start<=n.start+n.size?n.size=Math.max(n.size,s.start+s.data.byteLength-n.start):i.push({start:s.start,size:s.data.byteLength})}for(let t of i){t.data=new Uint8Array(t.size);for(let n of O(this,Ms))t.start<=n.start&&n.start<t.start+t.size&&t.data.set(n.data,n.start-t.start);O(this,tr)?(ot(this,Yo,kc).call(this,t.data,t.start),ot(this,cr,Jo).call(this)):O(this,lr).options.onData?.(t.data,t.start)}O(this,Ms).length=0}finalize(){O(this,tr)&&ot(this,cr,Jo).call(this,!0)}};lr=new WeakMap;Ms=new WeakMap;tr=new WeakMap;Wi=new WeakMap;In=new WeakMap;Yo=new WeakSet;kc=function(i,e){let t=O(this,In).findIndex(o=>o.start<=e&&e<o.start+O(this,Wi));t===-1&&(t=ot(this,Jh,Ip).call(this,e));let n=O(this,In)[t],s=e-n.start,a=i.subarray(0,Math.min(O(this,Wi)-s,i.byteLength));n.data.set(a,s);let r={start:s,end:s+a.byteLength};if(ot(this,Yh,Lp).call(this,n,r),n.written[0].start===0&&n.written[0].end===O(this,Wi)&&(n.shouldFlush=!0),O(this,In).length>Wg){for(let o=0;o<O(this,In).length-1;o++)O(this,In)[o].shouldFlush=!0;ot(this,cr,Jo).call(this)}a.byteLength<i.byteLength&&ot(this,Yo,kc).call(this,i.subarray(a.byteLength),e+a.byteLength)};Yh=new WeakSet;Lp=function(i,e){let t=0,n=i.written.length-1,s=-1;for(;t<=n;){let a=Math.floor(t+(n-t+1)/2);i.written[a].start<=e.start?(t=a+1,s=a):n=a-1}for(i.written.splice(s+1,0,e),(s===-1||i.written[s].end<e.start)&&s++;s<i.written.length-1&&i.written[s].end>=i.written[s+1].start;)i.written[s].end=Math.max(i.written[s].end,i.written[s+1].end),i.written.splice(s+1,1)};Jh=new WeakSet;Ip=function(i){let t={start:Math.floor(i/O(this,Wi))*O(this,Wi),data:new Uint8Array(O(this,Wi)),written:[],shouldFlush:!1};return O(this,In).push(t),O(this,In).sort((n,s)=>n.start-s.start),O(this,In).indexOf(t)};cr=new WeakSet;Jo=function(i=!1){for(let e=0;e<O(this,In).length;e++){let t=O(this,In)[e];if(!(!t.shouldFlush&&!i)){for(let n of t.written)O(this,lr).options.onData?.(t.data.subarray(n.start,n.end),t.start+n.start);O(this,In).splice(e--,1)}}};var qg=class extends Zh{constructor(i){super(new Pp({onData:(e,t)=>i.stream.write({type:"write",data:e,position:t}),chunked:!0,chunkSize:i.options?.chunkSize}))}},Bc=1e3,Xg=["avc","hevc","vp9","av1"],jg=["aac","opus"],Kg=2082844800,$g=["strict","offset","cross-track-offset"],Be,qe,Zo,Cn,on,en,da,fa,Qh,ws,Ts,hr,zc,Np,Gc,Fp,ed,Up,Hc,Op,td,kp,Oo,Vc,di,Ui,nd,Bp,dr,Qo,el,id,wa,Hr,ko,Wc,Yg=class{constructor(i){if(et(this,zc),et(this,Gc),et(this,ed),et(this,Hc),et(this,td),et(this,Oo),et(this,di),et(this,nd),et(this,dr),et(this,el),et(this,wa),et(this,ko),et(this,Be,void 0),et(this,qe,void 0),et(this,Zo,void 0),et(this,Cn,void 0),et(this,on,null),et(this,en,null),et(this,da,Math.floor(Date.now()/1e3)+Kg),et(this,fa,[]),et(this,Qh,1),et(this,ws,[]),et(this,Ts,[]),et(this,hr,!1),ot(this,zc,Np).call(this,i),i.video=or(i.video),i.audio=or(i.audio),i.fastStart=or(i.fastStart),this.target=i.target,nn(this,Be,{firstTimestampBehavior:"strict",...i}),i.target instanceof Cp)nn(this,qe,new Hg(i.target));else if(i.target instanceof Pp)nn(this,qe,new Zh(i.target));else if(i.target instanceof Gg)nn(this,qe,new qg(i.target));else throw new Error(`Invalid target: ${i.target}`);ot(this,Hc,Op).call(this),ot(this,Gc,Fp).call(this)}addVideoChunk(i,e,t,n){if(!(i instanceof EncodedVideoChunk))throw new TypeError("addVideoChunk's first argument (sample) must be of type EncodedVideoChunk.");if(e&&typeof e!="object")throw new TypeError("addVideoChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addVideoChunk's third argument (timestamp), when provided, must be a non-negative real number.");if(n!==void 0&&!Number.isFinite(n))throw new TypeError("addVideoChunk's fourth argument (compositionTimeOffset), when provided, must be a real number.");let s=new Uint8Array(i.byteLength);i.copyTo(s),this.addVideoChunkRaw(s,i.type,t??i.timestamp,i.duration,e,n)}addVideoChunkRaw(i,e,t,n,s,a){if(!(i instanceof Uint8Array))throw new TypeError("addVideoChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addVideoChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addVideoChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addVideoChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addVideoChunkRaw's fifth argument (meta), when provided, must be an object.");if(a!==void 0&&!Number.isFinite(a))throw new TypeError("addVideoChunkRaw's sixth argument (compositionTimeOffset), when provided, must be a real number.");if(ot(this,ko,Wc).call(this),!O(this,Be).video)throw new Error("No video track declared.");if(typeof O(this,Be).fastStart=="object"&&O(this,on).samples.length===O(this,Be).fastStart.expectedVideoChunks)throw new Error(`Cannot add more video chunks than specified in 'fastStart' (${O(this,Be).fastStart.expectedVideoChunks}).`);let r=ot(this,Oo,Vc).call(this,O(this,on),i,e,t,n,s,a);if(O(this,Be).fastStart==="fragmented"&&O(this,en)){for(;O(this,Ts).length>0&&O(this,Ts)[0].decodeTimestamp<=r.decodeTimestamp;){let o=O(this,Ts).shift();ot(this,di,Ui).call(this,O(this,en),o)}r.decodeTimestamp<=O(this,en).lastDecodeTimestamp?ot(this,di,Ui).call(this,O(this,on),r):O(this,ws).push(r)}else ot(this,di,Ui).call(this,O(this,on),r)}addAudioChunk(i,e,t){if(!(i instanceof EncodedAudioChunk))throw new TypeError("addAudioChunk's first argument (sample) must be of type EncodedAudioChunk.");if(e&&typeof e!="object")throw new TypeError("addAudioChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addAudioChunk's third argument (timestamp), when provided, must be a non-negative real number.");let n=new Uint8Array(i.byteLength);i.copyTo(n),this.addAudioChunkRaw(n,i.type,t??i.timestamp,i.duration,e)}addAudioChunkRaw(i,e,t,n,s){if(!(i instanceof Uint8Array))throw new TypeError("addAudioChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addAudioChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addAudioChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addAudioChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addAudioChunkRaw's fifth argument (meta), when provided, must be an object.");if(ot(this,ko,Wc).call(this),!O(this,Be).audio)throw new Error("No audio track declared.");if(typeof O(this,Be).fastStart=="object"&&O(this,en).samples.length===O(this,Be).fastStart.expectedAudioChunks)throw new Error(`Cannot add more audio chunks than specified in 'fastStart' (${O(this,Be).fastStart.expectedAudioChunks}).`);let a=ot(this,Oo,Vc).call(this,O(this,en),i,e,t,n,s);if(O(this,Be).fastStart==="fragmented"&&O(this,on)){for(;O(this,ws).length>0&&O(this,ws)[0].decodeTimestamp<=a.decodeTimestamp;){let r=O(this,ws).shift();ot(this,di,Ui).call(this,O(this,on),r)}a.decodeTimestamp<=O(this,on).lastDecodeTimestamp?ot(this,di,Ui).call(this,O(this,en),a):O(this,Ts).push(a)}else ot(this,di,Ui).call(this,O(this,en),a)}finalize(){if(O(this,hr))throw new Error("Cannot finalize a muxer more than once.");if(O(this,Be).fastStart==="fragmented"){for(let e of O(this,ws))ot(this,di,Ui).call(this,O(this,on),e);for(let e of O(this,Ts))ot(this,di,Ui).call(this,O(this,en),e);ot(this,el,id).call(this,!1)}else O(this,on)&&ot(this,dr,Qo).call(this,O(this,on)),O(this,en)&&ot(this,dr,Qo).call(this,O(this,en));let i=[O(this,on),O(this,en)].filter(Boolean);if(O(this,Be).fastStart==="in-memory"){let e;for(let n=0;n<2;n++){let s=No(i,O(this,da)),a=O(this,qe).measureBox(s);e=O(this,qe).measureBox(O(this,Cn));let r=O(this,qe).pos+a+e;for(let o of O(this,fa)){o.offset=r;for(let{data:l}of o.samples)r+=l.byteLength,e+=l.byteLength}if(r<2**32)break;e>=2**32&&(O(this,Cn).largeSize=!0)}let t=No(i,O(this,da));O(this,qe).writeBox(t),O(this,Cn).size=e,O(this,qe).writeBox(O(this,Cn));for(let n of O(this,fa))for(let s of n.samples)O(this,qe).write(s.data),s.data=null}else if(O(this,Be).fastStart==="fragmented"){let e=O(this,qe).pos,t=Ng(i);O(this,qe).writeBox(t);let n=O(this,qe).pos-e;O(this,qe).seek(O(this,qe).pos-4),O(this,qe).writeU32(n)}else{let e=O(this,qe).offsets.get(O(this,Cn)),t=O(this,qe).pos-e;O(this,Cn).size=t,O(this,Cn).largeSize=t>=2**32,O(this,qe).patchBox(O(this,Cn));let n=No(i,O(this,da));if(typeof O(this,Be).fastStart=="object"){O(this,qe).seek(O(this,Zo)),O(this,qe).writeBox(n);let s=e-O(this,qe).pos;O(this,qe).writeBox(K0(s))}else O(this,qe).writeBox(n)}ot(this,wa,Hr).call(this),O(this,qe).finalize(),nn(this,hr,!0)}};Be=new WeakMap;qe=new WeakMap;Zo=new WeakMap;Cn=new WeakMap;on=new WeakMap;en=new WeakMap;da=new WeakMap;fa=new WeakMap;Qh=new WeakMap;ws=new WeakMap;Ts=new WeakMap;hr=new WeakMap;zc=new WeakSet;Np=function(i){if(typeof i!="object")throw new TypeError("The muxer requires an options object to be passed to its constructor.");if(!(i.target instanceof yl))throw new TypeError("The target must be provided and an instance of Target.");if(i.video){if(!Xg.includes(i.video.codec))throw new TypeError(`Unsupported video codec: ${i.video.codec}`);if(!Number.isInteger(i.video.width)||i.video.width<=0)throw new TypeError(`Invalid video width: ${i.video.width}. Must be a positive integer.`);if(!Number.isInteger(i.video.height)||i.video.height<=0)throw new TypeError(`Invalid video height: ${i.video.height}. Must be a positive integer.`);const e=i.video.rotation;if(typeof e=="number"&&![0,90,180,270].includes(e))throw new TypeError(`Invalid video rotation: ${e}. Has to be 0, 90, 180 or 270.`);if(Array.isArray(e)&&(e.length!==9||e.some(t=>typeof t!="number")))throw new TypeError(`Invalid video transformation matrix: ${e.join()}`);if(i.video.frameRate!==void 0&&(!Number.isInteger(i.video.frameRate)||i.video.frameRate<=0))throw new TypeError(`Invalid video frame rate: ${i.video.frameRate}. Must be a positive integer.`)}if(i.audio){if(!jg.includes(i.audio.codec))throw new TypeError(`Unsupported audio codec: ${i.audio.codec}`);if(!Number.isInteger(i.audio.numberOfChannels)||i.audio.numberOfChannels<=0)throw new TypeError(`Invalid number of audio channels: ${i.audio.numberOfChannels}. Must be a positive integer.`);if(!Number.isInteger(i.audio.sampleRate)||i.audio.sampleRate<=0)throw new TypeError(`Invalid audio sample rate: ${i.audio.sampleRate}. Must be a positive integer.`)}if(i.firstTimestampBehavior&&!$g.includes(i.firstTimestampBehavior))throw new TypeError(`Invalid first timestamp behavior: ${i.firstTimestampBehavior}`);if(typeof i.fastStart=="object"){if(i.video){if(i.fastStart.expectedVideoChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedVideoChunks'.");if(!Number.isInteger(i.fastStart.expectedVideoChunks)||i.fastStart.expectedVideoChunks<0)throw new TypeError("'expectedVideoChunks' must be a non-negative integer.")}if(i.audio){if(i.fastStart.expectedAudioChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedAudioChunks'.");if(!Number.isInteger(i.fastStart.expectedAudioChunks)||i.fastStart.expectedAudioChunks<0)throw new TypeError("'expectedAudioChunks' must be a non-negative integer.")}}else if(![!1,"in-memory","fragmented"].includes(i.fastStart))throw new TypeError("'fastStart' option must be false, 'in-memory', 'fragmented' or an object.");if(i.minFragmentDuration!==void 0&&(!Number.isFinite(i.minFragmentDuration)||i.minFragmentDuration<0))throw new TypeError("'minFragmentDuration' must be a non-negative number.")};Gc=new WeakSet;Fp=function(){if(O(this,qe).writeBox(j0({holdsAvc:O(this,Be).video?.codec==="avc",fragmented:O(this,Be).fastStart==="fragmented"})),nn(this,Zo,O(this,qe).pos),O(this,Be).fastStart==="in-memory")nn(this,Cn,Uc(!1));else if(O(this,Be).fastStart!=="fragmented"){if(typeof O(this,Be).fastStart=="object"){let i=ot(this,ed,Up).call(this);O(this,qe).seek(O(this,qe).pos+i)}nn(this,Cn,Uc(!0)),O(this,qe).writeBox(O(this,Cn))}ot(this,wa,Hr).call(this)};ed=new WeakSet;Up=function(){if(typeof O(this,Be).fastStart!="object")return;let i=0,e=[O(this,Be).fastStart.expectedVideoChunks,O(this,Be).fastStart.expectedAudioChunks];for(let t of e)t&&(i+=8*Math.ceil(2/3*t),i+=4*t,i+=12*Math.ceil(2/3*t),i+=4*t,i+=8*t);return i+=4096,i};Hc=new WeakSet;Op=function(){if(O(this,Be).video&&nn(this,on,{id:1,info:{type:"video",codec:O(this,Be).video.codec,width:O(this,Be).video.width,height:O(this,Be).video.height,rotation:O(this,Be).video.rotation??0,decoderConfig:null},timescale:O(this,Be).video.frameRate??57600,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),O(this,Be).audio&&(nn(this,en,{id:O(this,Be).video?2:1,info:{type:"audio",codec:O(this,Be).audio.codec,numberOfChannels:O(this,Be).audio.numberOfChannels,sampleRate:O(this,Be).audio.sampleRate,decoderConfig:null},timescale:O(this,Be).audio.sampleRate,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),O(this,Be).audio.codec==="aac")){let i=ot(this,td,kp).call(this,2,O(this,Be).audio.sampleRate,O(this,Be).audio.numberOfChannels);O(this,en).info.decoderConfig={codec:O(this,Be).audio.codec,description:i,numberOfChannels:O(this,Be).audio.numberOfChannels,sampleRate:O(this,Be).audio.sampleRate}}};td=new WeakSet;kp=function(i,e,t){let s=[96e3,88200,64e3,48e3,44100,32e3,24e3,22050,16e3,12e3,11025,8e3,7350].indexOf(e),a=t,r="";r+=i.toString(2).padStart(5,"0"),r+=s.toString(2).padStart(4,"0"),s===15&&(r+=e.toString(2).padStart(24,"0")),r+=a.toString(2).padStart(4,"0");let o=Math.ceil(r.length/8)*8;r=r.padEnd(o,"0");let l=new Uint8Array(r.length/8);for(let c=0;c<r.length;c+=8)l[c/8]=parseInt(r.slice(c,c+8),2);return l};Oo=new WeakSet;Vc=function(i,e,t,n,s,a,r){let o=n/1e6,l=(n-(r??0))/1e6,c=s/1e6,h=ot(this,nd,Bp).call(this,o,l,i);return o=h.presentationTimestamp,l=h.decodeTimestamp,a?.decoderConfig&&(i.info.decoderConfig===null?i.info.decoderConfig=a.decoderConfig:Object.assign(i.info.decoderConfig,a.decoderConfig)),{presentationTimestamp:o,decodeTimestamp:l,duration:c,data:e,size:e.byteLength,type:t,timescaleUnitsToNextSample:vi(c,i.timescale)}};di=new WeakSet;Ui=function(i,e){O(this,Be).fastStart!=="fragmented"&&i.samples.push(e);const t=vi(e.presentationTimestamp-e.decodeTimestamp,i.timescale);if(i.lastTimescaleUnits!==null){let s=vi(e.decodeTimestamp,i.timescale,!1),a=Math.round(s-i.lastTimescaleUnits);if(i.lastTimescaleUnits+=a,i.lastSample.timescaleUnitsToNextSample=a,O(this,Be).fastStart!=="fragmented"){let r=$o(i.timeToSampleTable);r.sampleCount===1?(r.sampleDelta=a,r.sampleCount++):r.sampleDelta===a?r.sampleCount++:(r.sampleCount--,i.timeToSampleTable.push({sampleCount:2,sampleDelta:a}));const o=$o(i.compositionTimeOffsetTable);o.sampleCompositionTimeOffset===t?o.sampleCount++:i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t})}}else i.lastTimescaleUnits=0,O(this,Be).fastStart!=="fragmented"&&(i.timeToSampleTable.push({sampleCount:1,sampleDelta:vi(e.duration,i.timescale)}),i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t}));i.lastSample=e;let n=!1;if(!i.currentChunk)n=!0;else{let s=e.presentationTimestamp-i.currentChunk.startTimestamp;if(O(this,Be).fastStart==="fragmented"){let a=O(this,on)??O(this,en);const r=O(this,Be).minFragmentDuration??1;i===a&&e.type==="key"&&s>=r&&(n=!0,ot(this,el,id).call(this))}else n=s>=.5}n&&(i.currentChunk&&ot(this,dr,Qo).call(this,i),i.currentChunk={startTimestamp:e.presentationTimestamp,samples:[]}),i.currentChunk.samples.push(e)};nd=new WeakSet;Bp=function(i,e,t){const n=O(this,Be).firstTimestampBehavior==="strict",s=t.lastDecodeTimestamp===-1;if(n&&s&&e!==0)throw new Error(`The first chunk for your media track must have a timestamp of 0 (received DTS=${e}).Non-zero first timestamps are often caused by directly piping frames or audio data from a MediaStreamTrack into the encoder. Their timestamps are typically relative to the age of thedocument, which is probably what you want.

If you want to offset all timestamps of a track such that the first one is zero, set firstTimestampBehavior: 'offset' in the options.
`);if(O(this,Be).firstTimestampBehavior==="offset"||O(this,Be).firstTimestampBehavior==="cross-track-offset"){t.firstDecodeTimestamp===void 0&&(t.firstDecodeTimestamp=e);let r;O(this,Be).firstTimestampBehavior==="offset"?r=t.firstDecodeTimestamp:r=Math.min(O(this,on)?.firstDecodeTimestamp??1/0,O(this,en)?.firstDecodeTimestamp??1/0),e-=r,i-=r}if(e<t.lastDecodeTimestamp)throw new Error(`Timestamps must be monotonically increasing (DTS went from ${t.lastDecodeTimestamp*1e6} to ${e*1e6}).`);return t.lastDecodeTimestamp=e,{presentationTimestamp:i,decodeTimestamp:e}};dr=new WeakSet;Qo=function(i){if(O(this,Be).fastStart==="fragmented")throw new Error("Can't finalize individual chunks if 'fastStart' is set to 'fragmented'.");if(i.currentChunk){if(i.finalizedChunks.push(i.currentChunk),O(this,fa).push(i.currentChunk),(i.compactlyCodedChunkTable.length===0||$o(i.compactlyCodedChunkTable).samplesPerChunk!==i.currentChunk.samples.length)&&i.compactlyCodedChunkTable.push({firstChunk:i.finalizedChunks.length,samplesPerChunk:i.currentChunk.samples.length}),O(this,Be).fastStart==="in-memory"){i.currentChunk.offset=0;return}i.currentChunk.offset=O(this,qe).pos;for(let e of i.currentChunk.samples)O(this,qe).write(e.data),e.data=null;ot(this,wa,Hr).call(this)}};el=new WeakSet;id=function(i=!0){if(O(this,Be).fastStart!=="fragmented")throw new Error("Can't finalize a fragment unless 'fastStart' is set to 'fragmented'.");let e=[O(this,on),O(this,en)].filter(o=>o&&o.currentChunk);if(e.length===0)return;let t=W0(this,Qh)._++;if(t===1){let o=No(e,O(this,da),!0);O(this,qe).writeBox(o)}let n=O(this,qe).pos,s=cu(t,e);O(this,qe).writeBox(s);{let o=Uc(!1),l=0;for(let h of e)for(let d of h.currentChunk.samples)l+=d.size;let c=O(this,qe).measureBox(o)+l;c>=2**32&&(o.largeSize=!0,c=O(this,qe).measureBox(o)+l),o.size=c,O(this,qe).writeBox(o)}for(let o of e){o.currentChunk.offset=O(this,qe).pos,o.currentChunk.moofOffset=n;for(let l of o.currentChunk.samples)O(this,qe).write(l.data),l.data=null}let a=O(this,qe).pos;O(this,qe).seek(O(this,qe).offsets.get(s));let r=cu(t,e);O(this,qe).writeBox(r),O(this,qe).seek(a);for(let o of e)o.finalizedChunks.push(o.currentChunk),O(this,fa).push(o.currentChunk),o.currentChunk=null;i&&ot(this,wa,Hr).call(this)};wa=new WeakSet;Hr=function(){O(this,qe)instanceof Zh&&O(this,qe).flush()};ko=new WeakSet;Wc=function(){if(O(this,hr))throw new Error("Cannot add new video or audio chunks after the file has been finalized.")};const zp=30,kl=[zp,24,20,15,10];class hu{level=0;due=-1/0;pressure=0;healthySince=0;previousDraw=-1/0;get interval(){return 1e6/kl[this.level]}next(e,t){const n=e-this.previousDraw;this.previousDraw=e;const s=Math.min(n/2,this.interval*.45);if(e+s<this.due)return;const a=t>=2,r=Number.isFinite(this.due)&&e-this.due>this.interval*.8,o=a||r||n>this.interval*1.08;if(this.pressure=o?this.pressure+2:Math.max(0,this.pressure-1),(o||t||n>1e6/kl[Math.max(0,this.level-1)]*1.03)&&(this.healthySince=e),this.pressure>=6?(this.level=Math.min(kl.length-1,this.level+1),this.pressure=0):this.level&&e-this.healthySince>=4e6&&(this.level--,this.healthySince=e),a){this.due=e+this.interval;return}const l=Math.abs(e-this.due)<=this.interval/2?this.due:e;return this.due=l+this.interval,{timestamp:Math.round(l),duration:Math.round(this.interval)}}}const Jg=3e7;class Zg{video=[];audio=[];bytes=0;latest=0;expire(e){this.latest=Math.max(this.latest,e);const t=this.latest-Jg;for(;;){for(;this.video.length&&(this.video[0].timestamp<t||this.video[0].type!=="key");)this.bytes-=this.video.shift().byteLength;const n=this.video[0]?.timestamp??t;for(;this.audio.length&&(this.audio[0].timestamp<n||!this.video.length&&this.bytes>16e6);)this.bytes-=this.audio.shift().byteLength;if(this.bytes<=16e6||!this.video.length)break;this.bytes-=this.video.shift().byteLength}}pushVideo(e){this.video.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}pushAudio(e){this.audio.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}clear(){this.video.length=this.audio.length=this.bytes=this.latest=0}}const bi=48e3;class Qg{lanes={mic:new Float32Array(bi*30),speaker:new Float32Array(bi*30)};end={mic:0,speaker:0};cursor=0;append(e,t,n,s){const a=this.lanes[e];if(!n){a.fill(0),this.end[e]=0;return}if(n<3e3||n>384e3||!Number.isFinite(n))return;let r=Math.max(this.end[e],this.cursor,s);const o=Math.min(Math.floor(t.length*bi/n),this.cursor+a.length-r);for(let l=0;l<o;l++)a[r++%a.length]=t[Math.floor(l*n/bi)];this.end[e]=r}take(e){const t=new Float32Array(e),{mic:n,speaker:s}=this.lanes;for(let a=0;a<e;a++){const r=this.cursor++%n.length;t[a]=Math.max(-1,Math.min(1,n[r]+s[r])),n[r]=s[r]=0}return t}}let Gp;function du(i){Gp=i}function Bl(i,e,t){Gp?.(i,e,t)}const is=1280,ca=720,uu={codec:"avc1.42001f",width:is,height:ca,bitrate:25e5,framerate:zp,latencyMode:"realtime",avc:{format:"avc"}},fu={codec:"mp4a.40.2",sampleRate:bi,numberOfChannels:1,bitrate:96e3},gs=()=>Math.round(performance.now()*1e3);let Oa="";const e1=(i,e)=>{Oa&&URL.revokeObjectURL(Oa);const t=document.createElement("a"),n=URL.createObjectURL(i);t.href=Oa=n,t.download=e,t.click(),window.setTimeout(()=>{Oa===n&&(URL.revokeObjectURL(n),Oa="")},1e4)};function t1(i,e,t,n){const s=document.createElement("canvas");s.width=is,s.height=ca;const a=s.getContext("2d",{alpha:!1}),r=document.querySelector("#download"),o=document.getElementById("replay-seconds"),l=document.querySelector("#share"),c=document.getElementById("buffer"),h=document.getElementById("lamp-name"),d=document.createElement("canvas");d.width=924,d.height=128;const u=d.getContext("2d");let f="";function g(){const re=h.textContent||"Robot";re!==f&&(f=re,u.clearRect(0,0,d.width,d.height),u.shadowColor="#000a",u.shadowBlur=7,u.fillStyle="white",u.font="600 28px system-ui",u.fillText(re,20,44,880),u.font="600 20px system-ui",u.fillText("PhysicalAI",20,104)),a.drawImage(d,0,0,924,68,12,8,924,68),a.drawImage(d,0,68,160,60,12,652,160,60)}const b=new Zg;let m,p,x,y,v=0,S=0,T=new hu,_=-1/0,M=0,D="",A=0,R=0,L=!1,F=!1,C;const k=[];function z(re,V=!1,se=0){V&&gs()<R||c.textContent===re&&r.disabled===!V||(r.disabled=l.disabled=!V,c.textContent=re,o.textContent=se?se+" s":"",r.title=re,l.title=V?"Download MP4 and open an X draft. Attach the file yourself.":re)}function H(){++S,R=0,C=void 0,du();for(const re of k.splice(0))re();clearInterval(v),m?.state==="configured"&&m.close(),p?.state==="configured"&&p.close(),m=p=x=y=void 0,b.clear(),a.clearRect(0,0,is,ca),D="",T=new hu,_=-1/0,z("Replay waiting"),queueMicrotask(n)}function J(re){const V=new Qg,se=()=>Math.max(0,Math.round((gs()-M)*bi/1e6)),me=(_e,ne,ie)=>{re===S&&e[_e]&&V.append(_e,ne,ie,se())};du(me);function we(_e,ne){return i.subscribe(ne,ie=>{const{audio:ae,pcm_b64:Fe}=ie??{};if(ae?.sample_format!=="S16LE"||!Fe||!(ae.channels>=1&&ae.channels<=8))return;let De;try{De=atob(Fe)}catch{return}const He=new Float32Array(Math.floor(De.length/(2*ae.channels)));for(let Ve=0;Ve<He.length;Ve++){const lt=Ve*2*ae.channels;He[Ve]=((De.charCodeAt(lt+1)<<24|De.charCodeAt(lt)<<16)>>16)/32768}me(_e,He,ae.sample_rate)})}if(i.info?.name!=="simulated lamp-bridge"){const _e=new Map,ne=(ie,ae)=>{const Fe=_e.get(ie);!e[ie]||Fe?.topic===ae||(Fe?.release(),_e.delete(ie),ae&&_e.set(ie,{topic:ae,release:we(ie,ae)}))};C=()=>{const ie=[...i.channels.values()].filter(ae=>ae.schemaName?.endsWith("/Audio")).map(ae=>ae.topic).sort();ne("mic",ie.find(ae=>/(^|\/)mic(rophone)?\d*\/audio$/.test(ae))),ne("speaker",ie.find(ae=>/(^|\/)speaker\d*\/play$/.test(ae)))},C(),k.push(()=>{for(const ie of _e.values())ie.release()})}p=new AudioEncoder({output(_e,ne){re===S&&(ne?.decoderConfig&&(y=ne),b.pushAudio(_e))},error(){re===S&&(F=!1,G())}}),p.configure(fu);const le=()=>{if(re!==S||!p||p.state!=="configured")return;const _e=se();if(_e-V.cursor>bi*30){G();return}let ne=6-p.encodeQueueSize;for(;ne-- >0&&V.cursor+1024<=_e;){const ie=M+Math.round(1e6*V.cursor/bi),ae=new AudioData({format:"f32",sampleRate:bi,numberOfFrames:1024,numberOfChannels:1,timestamp:ie,data:V.take(1024)});try{p.encode(ae)}finally{ae.close()}}};p.ondequeue=le,v=window.setInterval(le,40)}function G(){if(H(),!L){z("Replay needs WebCodecs and H.264 on localhost or HTTPS");return}if(i.state.phase!=="open"||document.hidden)return;const re=S;M=gs(),m=new VideoEncoder({output(V,se){if(re!==S)return;se?.decoderConfig&&(x=se),b.pushVideo(V);const me=b.video[0];if(!me||!x||b.video.length<2)z("Waiting for a fresh frame");else{const we=Math.ceil((V.timestamp-me.timestamp)/1e6);z("Last "+we+" s in memory"+(p?"":" · silent"),!0,we)}},error(V){re===S&&(H(),z(V.message))}}),m.configure(uu),F&&(e.mic||e.speaker)&&J(re),k.push(i.subscribe("voice/said",V=>{const se=V?.text;typeof se=="string"&&(D=se,A=gs())}))}function j(re){const V=gs();if(m?.state!=="configured"||!re.width||!re.height)return;const se=T.next(V,m.encodeQueueSize);if(!se)return;const me=Math.max(is/re.width,ca/re.height),we=re.width*me,le=re.height*me;if(a.drawImage(re,(is-we)/2,(ca-le)/2,we,le),e.camera&&t.complete&&t.naturalWidth&&t.dataset.stale==="false"&&(a.save(),a.beginPath(),a.roundRect(1024,26,224,168,16),a.clip(),a.drawImage(t,1024,26,224,168),a.restore()),g(),D&&V-A<48e5){a.font="500 30px system-ui",a.textAlign="center";const ie=Math.min(960,a.measureText(D).width+44);a.fillStyle="#111820cd",a.beginPath(),a.roundRect((is-ie)/2,608,ie,64,18),a.fill(),a.fillStyle="#fff4de",a.fillText(D,is/2,650,ie-36)}const _e=new VideoFrame(s,se),ne=se.timestamp-_>=1e6;try{m.encode(_e,{keyFrame:ne})}finally{_e.close()}ne&&(_=se.timestamp)}function ee(re){if(b.expire(gs()),b.video.length<2||!x){z("Waiting for a fresh frame");return}const V=b.video[0].timestamp,se=b.video.at(-1),me=se.timestamp+(se.duration??0),we=b.audio.filter(ae=>ae.timestamp>=V&&ae.timestamp<me),le=we.length>0&&!!y,_e=new Cp,ne={expectedVideoChunks:b.video.length,expectedAudioChunks:we.length},ie=new Yg({target:_e,fastStart:ne,firstTimestampBehavior:"cross-track-offset",video:{codec:"avc",width:is,height:ca},audio:le?{codec:"aac",numberOfChannels:1,sampleRate:bi}:void 0});if(b.video.forEach((ae,Fe)=>ie.addVideoChunk(ae,Fe===0?x:void 0,ae.timestamp-V)),le&&we.forEach((ae,Fe)=>ie.addAudioChunk(ae,Fe===0?y:void 0,ae.timestamp-V)),ie.finalize(),e1(new Blob([_e.buffer],{type:"video/mp4"}),"physicalai-replay.mp4"),re){const ae=new URL("https://x.com/intent/post");ae.searchParams.set("text","I taught "+h.textContent+" a trick with PhysicalAI! #LampHackathon"),window.open(ae,"_blank","noopener,noreferrer")}}function he(re){R=0;try{ee(re)}catch{z("Could not save the MP4. Try again.",!0),R=gs()+3e6}}return r.onclick=()=>he(!1),l.onclick=()=>he(!0),document.addEventListener("visibilitychange",G),window.addEventListener("pagehide",H),typeof VideoEncoder<"u"&&Promise.all([VideoEncoder.isConfigSupported(uu),typeof AudioEncoder>"u"?void 0:AudioEncoder.isConfigSupported(fu).catch(()=>{})]).then(([re,V])=>{L=!!re.supported,F=!!V?.supported,G()}).catch(()=>z("MP4 unavailable")),G(),{frame:j,restart:G,channels:()=>C?.(),active:()=>m?.state==="configured"}}const n1="modulepreload",i1=function(i,e){return new URL(i,e).href},pu={},s1=function(e,t,n){let s=Promise.resolve();if(t&&t.length>0){let r=function(h){return Promise.all(h.map(d=>Promise.resolve(d).then(u=>({status:"fulfilled",value:u}),u=>({status:"rejected",reason:u}))))};const o=document.getElementsByTagName("link"),l=document.querySelector("meta[property=csp-nonce]"),c=l?.nonce||l?.getAttribute("nonce");s=r(t.map(h=>{if(h=i1(h,n),h in pu)return;pu[h]=!0;const d=h.endsWith(".css"),u=d?'[rel="stylesheet"]':"";if(!!n)for(let b=o.length-1;b>=0;b--){const m=o[b];if(m.href===h&&(!d||m.rel==="stylesheet"))return}else if(document.querySelector(`link[href="${h}"]${u}`))return;const g=document.createElement("link");if(g.rel=d?"stylesheet":n1,d||(g.as="script"),g.crossOrigin="",g.href=h,c&&g.setAttribute("nonce",c),document.head.appendChild(g),d)return new Promise((b,m)=>{g.addEventListener("load",b),g.addEventListener("error",()=>m(new Error(`Unable to preload CSS for ${h}`)))})}))}function a(r){const o=new Event("vite:preloadError",{cancelable:!0});if(o.payload=r,window.dispatchEvent(o),!o.defaultPrevented)throw r}return s.then(r=>{for(const o of r||[])o.status==="rejected"&&a(o.reason);return e().catch(a)})};/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */const sd="187",pa={ROTATE:0,DOLLY:1,PAN:2},ua={ROTATE:0,PAN:1,DOLLY_PAN:2,DOLLY_ROTATE:3},a1=0,mu=1,r1=2,ur=1,o1=2,nr=3,ls=0,fn=1,Nn=2,yn=0,fr=1,yr=2,gu=3,bu=4,Hp=5,_i=100,l1=101,c1=102,h1=103,d1=104,ir=200,u1=201,f1=202,p1=203,Vp=204,Wp=205,qc=206,m1=207,Xc=208,g1=209,b1=210,_1=211,v1=212,x1=213,y1=214,jc=0,Kc=1,$c=2,Sr=3,Yc=4,Jc=5,Zc=6,Qc=7,qp=0,S1=1,M1=2,qi=0,Xp=1,jp=2,Kp=3,Sl=4,$p=5,ad=6,Yp=7,_u="attached",w1="detached",Jp=300,Ns=301,Mr=302,Bo=303,zl=304,Jn=1e3,Un=1001,wr=1002,Ft=1003,Zp=1004,sr=1005,Nt=1006,zo=1007,si=1008,Mn=1009,Qp=1010,em=1011,Tr=1012,rd=1013,Si=1014,wn=1015,jt=1016,od=1017,ld=1018,Fs=1020,tm=35902,nm=35899,im=1021,sm=1022,Xn=1023,cs=1026,Hi=1027,cd=1028,hd=1029,Us=1030,dd=1031,ud=1033,Go=33776,Ho=33777,Vo=33778,Wo=33779,eh=35840,th=35841,nh=35842,ih=35843,sh=36196,ah=37492,rh=37496,oh=37488,lh=37489,tl=37490,ch=37491,hh=37808,dh=37809,uh=37810,fh=37811,ph=37812,mh=37813,gh=37814,bh=37815,_h=37816,vh=37817,xh=37818,yh=37819,Sh=37820,Mh=37821,wh=36492,Th=36494,Eh=36495,Ah=36283,Rh=36284,nl=36285,Ch=36286,Er=2300,Ar=2301,Gl=2302,vu=2303,xu=2400,yu=2401,Su=2402,T1=2500,E1=0,am=1,Ph=2,A1=3200,il=0,R1=1,rs="",Lt="srgb",En="srgb-linear",sl="linear",_t="srgb",Hl=7680,C1=519,P1=512,D1=513,L1=514,rm=515,I1=516,N1=517,om=518,lm=519,cm=35044,Mu="300 es",ai=2e3,Rr=2001;function F1(i){for(let e=i.length-1;e>=0;--e)if(i[e]>=65535)return!0;return!1}function U1(i){return ArrayBuffer.isView(i)&&!(i instanceof DataView)}function Cr(i){return document.createElementNS("http://www.w3.org/1999/xhtml",i)}function O1(){const i=Cr("canvas");return i.style.display="block",i}const wu={};function al(...i){const e="THREE."+i.shift();console.log(e,...i)}function hm(i){const e=i[0];if(typeof e=="string"&&e.startsWith("TSL:")){const t=i[1];t&&t.isStackTrace?i[0]+=" "+t.getLocation():i[1]='Stack trace not available. Enable "THREE.Node.captureStackTrace" to capture stack traces.'}return i}function Ne(...i){i=hm(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.warn(t.getError(e)):console.warn(e,...i)}}function We(...i){i=hm(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.error(t.getError(e)):console.error(e,...i)}}function ma(...i){const e=i.join(" ");e in wu||(wu[e]=!0,Ne(...i))}function k1(i,e,t){return new Promise(function(n,s){function a(){switch(i.clientWaitSync(e,i.SYNC_FLUSH_COMMANDS_BIT,0)){case i.WAIT_FAILED:s();break;case i.TIMEOUT_EXPIRED:setTimeout(a,t);break;default:n()}}setTimeout(a,t)})}const B1={[jc]:jc,[$c]:Zc,[Yc]:Yc,[Sr]:Jc,[Kc]:Kc,[Zc]:$c,[Qc]:Qc,[Jc]:Sr};class us{addEventListener(e,t){this._listeners===void 0&&(this._listeners={});const n=this._listeners;n[e]===void 0&&(n[e]=[]),n[e].indexOf(t)===-1&&n[e].push(t)}hasEventListener(e,t){const n=this._listeners;return n===void 0?!1:n[e]!==void 0&&n[e].indexOf(t)!==-1}removeEventListener(e,t){const n=this._listeners;if(n===void 0)return;const s=n[e];if(s!==void 0){const a=s.indexOf(t);a!==-1&&s.splice(a,1)}}dispatchEvent(e){const t=this._listeners;if(t===void 0)return;const n=t[e.type];if(n!==void 0){e.target=this;const s=n.slice(0);for(let a=0,r=s.length;a<r;a++)s[a].call(this,e);e.target=null}}}const hn=["00","01","02","03","04","05","06","07","08","09","0a","0b","0c","0d","0e","0f","10","11","12","13","14","15","16","17","18","19","1a","1b","1c","1d","1e","1f","20","21","22","23","24","25","26","27","28","29","2a","2b","2c","2d","2e","2f","30","31","32","33","34","35","36","37","38","39","3a","3b","3c","3d","3e","3f","40","41","42","43","44","45","46","47","48","49","4a","4b","4c","4d","4e","4f","50","51","52","53","54","55","56","57","58","59","5a","5b","5c","5d","5e","5f","60","61","62","63","64","65","66","67","68","69","6a","6b","6c","6d","6e","6f","70","71","72","73","74","75","76","77","78","79","7a","7b","7c","7d","7e","7f","80","81","82","83","84","85","86","87","88","89","8a","8b","8c","8d","8e","8f","90","91","92","93","94","95","96","97","98","99","9a","9b","9c","9d","9e","9f","a0","a1","a2","a3","a4","a5","a6","a7","a8","a9","aa","ab","ac","ad","ae","af","b0","b1","b2","b3","b4","b5","b6","b7","b8","b9","ba","bb","bc","bd","be","bf","c0","c1","c2","c3","c4","c5","c6","c7","c8","c9","ca","cb","cc","cd","ce","cf","d0","d1","d2","d3","d4","d5","d6","d7","d8","d9","da","db","dc","dd","de","df","e0","e1","e2","e3","e4","e5","e6","e7","e8","e9","ea","eb","ec","ed","ee","ef","f0","f1","f2","f3","f4","f5","f6","f7","f8","f9","fa","fb","fc","fd","fe","ff"];let Tu=1234567;const pr=Math.PI/180,Ta=180/Math.PI;function Mi(){const i=Math.random()*4294967295|0,e=Math.random()*4294967295|0,t=Math.random()*4294967295|0,n=Math.random()*4294967295|0;return(hn[i&255]+hn[i>>8&255]+hn[i>>16&255]+hn[i>>24&255]+"-"+hn[e&255]+hn[e>>8&255]+"-"+hn[e>>16&15|64]+hn[e>>24&255]+"-"+hn[t&63|128]+hn[t>>8&255]+"-"+hn[t>>16&255]+hn[t>>24&255]+hn[n&255]+hn[n>>8&255]+hn[n>>16&255]+hn[n>>24&255]).toLowerCase()}function tt(i,e,t){return Math.max(e,Math.min(t,i))}function fd(i,e){return(i%e+e)%e}function z1(i,e,t,n,s){return n+(i-e)*(s-n)/(t-e)}function G1(i,e,t){return i!==e?(t-i)/(e-i):0}function mr(i,e,t){return(1-t)*i+t*e}function H1(i,e,t,n){return mr(i,e,1-Math.exp(-t*n))}function V1(i,e=1){return e-Math.abs(fd(i,e*2)-e)}function W1(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*(3-2*i))}function q1(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*i*(i*(i*6-15)+10))}function X1(i,e){return i+Math.floor(Math.random()*(e-i+1))}function j1(i,e){return i+Math.random()*(e-i)}function K1(i){return i*(.5-Math.random())}function $1(i){i!==void 0&&(Tu=i);let e=Tu+=1831565813;return e=Math.imul(e^e>>>15,e|1),e^=e+Math.imul(e^e>>>7,e|61),((e^e>>>14)>>>0)/4294967296}function Y1(i){return i*pr}function J1(i){return i*Ta}function Z1(i){return i>0&&Number.isInteger(i)&&2**Math.round(Math.log2(i))===i}function Q1(i){return Math.pow(2,Math.ceil(Math.log(i)/Math.LN2))}function dm(i){return Math.pow(2,Math.floor(Math.log(i)/Math.LN2))}function eb(i,e,t,n,s){const a=Math.cos,r=Math.sin,o=a(t/2),l=r(t/2),c=a((e+n)/2),h=r((e+n)/2),d=a((e-n)/2),u=r((e-n)/2),f=a((n-e)/2),g=r((n-e)/2);switch(s){case"XYX":i.set(o*h,l*d,l*u,o*c);break;case"YZY":i.set(l*u,o*h,l*d,o*c);break;case"ZXZ":i.set(l*d,l*u,o*h,o*c);break;case"XZX":i.set(o*h,l*g,l*f,o*c);break;case"YXY":i.set(l*f,o*h,l*g,o*c);break;case"ZYZ":i.set(l*g,l*f,o*h,o*c);break;default:Ne("MathUtils: .setQuaternionFromProperEuler() encountered an unknown order: "+s)}}function Ml(i){switch(i.constructor){case Uint32Array:return 4294967295;case Uint16Array:return 65535;case Uint8Array:case Uint8ClampedArray:return 255;case Int32Array:return 2147483647;case Int16Array:return 32767;case Int8Array:return 127;default:return}}function pd(i,e){if(e.constructor===Float32Array)return i;const t=Ml(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.max(i/t,-1)}function md(i,e){if(e.constructor===Float32Array)return i;const t=Ml(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.round(i*t)}const Pr={DEG2RAD:pr,RAD2DEG:Ta,generateUUID:Mi,clamp:tt,euclideanModulo:fd,mapLinear:z1,inverseLerp:G1,lerp:mr,damp:H1,pingpong:V1,smoothstep:W1,smootherstep:q1,randInt:X1,randFloat:j1,randFloatSpread:K1,seededRandom:$1,degToRad:Y1,radToDeg:J1,isPowerOfTwo:Z1,ceilPowerOfTwo:Q1,floorPowerOfTwo:dm,setQuaternionFromProperEuler:eb,normalize:md,denormalize:pd};class Ee{static{this.prototype.isVector2=!0}constructor(e=0,t=0){this.x=e,this.y=t}get width(){return this.x}set width(e){this.x=e}get height(){return this.y}set height(e){this.y=e}set(e,t){return this.x=e,this.y=t,this}setScalar(e){return this.x=e,this.y=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;default:throw new Error("THREE.Vector2: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;default:throw new Error("THREE.Vector2: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y)}copy(e){return this.x=e.x,this.y=e.y,this}add(e){return this.x+=e.x,this.y+=e.y,this}addScalar(e){return this.x+=e,this.y+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this}subScalar(e){return this.x-=e,this.y-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this}multiply(e){return this.x*=e.x,this.y*=e.y,this}multiplyScalar(e){return this.x*=e,this.y*=e,this}divide(e){return this.x/=e.x,this.y/=e.y,this}divideScalar(e){return this.multiplyScalar(1/e)}applyMatrix3(e){const t=this.x,n=this.y,s=e.elements;return this.x=s[0]*t+s[3]*n+s[6],this.y=s[1]*t+s[4]*n+s[7],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this}clamp(e,t){return this.x=tt(this.x,e.x,t.x),this.y=tt(this.y,e.y,t.y),this}clampScalar(e,t){return this.x=tt(this.x,e,t),this.y=tt(this.y,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(tt(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this}negate(){return this.x=-this.x,this.y=-this.y,this}dot(e){return this.x*e.x+this.y*e.y}cross(e){return this.x*e.y-this.y*e.x}lengthSq(){return this.x*this.x+this.y*this.y}length(){return Math.sqrt(this.x*this.x+this.y*this.y)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)}normalize(){return this.divideScalar(this.length()||1)}angle(){return Math.atan2(-this.y,-this.x)+Math.PI}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(tt(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y;return t*t+n*n}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this}equals(e){return e.x===this.x&&e.y===this.y}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this}rotateAround(e,t){const n=Math.cos(t),s=Math.sin(t),a=this.x-e.x,r=this.y-e.y;return this.x=a*n-r*s+e.x,this.y=a*s+r*n+e.y,this}random(){return this.x=Math.random(),this.y=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y}}class Zn{constructor(e=0,t=0,n=0,s=1){this.isQuaternion=!0,this._x=e,this._y=t,this._z=n,this._w=s}static slerpFlat(e,t,n,s,a,r,o){let l=n[s+0],c=n[s+1],h=n[s+2],d=n[s+3],u=a[r+0],f=a[r+1],g=a[r+2],b=a[r+3];if(d!==b||l!==u||c!==f||h!==g){let m=l*u+c*f+h*g+d*b;m<0&&(u=-u,f=-f,g=-g,b=-b,m=-m);let p=1-o;if(m<.9995){const x=Math.acos(m),y=Math.sin(x);p=Math.sin(p*x)/y,o=Math.sin(o*x)/y,l=l*p+u*o,c=c*p+f*o,h=h*p+g*o,d=d*p+b*o}else{l=l*p+u*o,c=c*p+f*o,h=h*p+g*o,d=d*p+b*o;const x=1/Math.sqrt(l*l+c*c+h*h+d*d);l*=x,c*=x,h*=x,d*=x}}e[t]=l,e[t+1]=c,e[t+2]=h,e[t+3]=d}static multiplyQuaternionsFlat(e,t,n,s,a,r){const o=n[s],l=n[s+1],c=n[s+2],h=n[s+3],d=a[r],u=a[r+1],f=a[r+2],g=a[r+3];return e[t]=o*g+h*d+l*f-c*u,e[t+1]=l*g+h*u+c*d-o*f,e[t+2]=c*g+h*f+o*u-l*d,e[t+3]=h*g-o*d-l*u-c*f,e}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get w(){return this._w}set w(e){this._w=e,this._onChangeCallback()}set(e,t,n,s){return this._x=e,this._y=t,this._z=n,this._w=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._w)}copy(e){return this._x=e.x,this._y=e.y,this._z=e.z,this._w=e.w,this._onChangeCallback(),this}setFromEuler(e,t=!0){const n=e._x,s=e._y,a=e._z,r=e._order,o=Math.cos,l=Math.sin,c=o(n/2),h=o(s/2),d=o(a/2),u=l(n/2),f=l(s/2),g=l(a/2);switch(r){case"XYZ":this._x=u*h*d+c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d-u*f*g;break;case"YXZ":this._x=u*h*d+c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d+u*f*g;break;case"ZXY":this._x=u*h*d-c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d-u*f*g;break;case"ZYX":this._x=u*h*d-c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d+u*f*g;break;case"YZX":this._x=u*h*d+c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d-u*f*g;break;case"XZY":this._x=u*h*d-c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d+u*f*g;break;default:Ne("Quaternion: .setFromEuler() encountered an unknown order: "+r)}return t===!0&&this._onChangeCallback(),this}setFromAxisAngle(e,t){const n=t/2,s=Math.sin(n);return this._x=e.x*s,this._y=e.y*s,this._z=e.z*s,this._w=Math.cos(n),this._onChangeCallback(),this}setFromRotationMatrix(e){const t=e.elements,n=t[0],s=t[4],a=t[8],r=t[1],o=t[5],l=t[9],c=t[2],h=t[6],d=t[10],u=n+o+d;if(u>0){const f=.5/Math.sqrt(u+1);this._w=.25/f,this._x=(h-l)*f,this._y=(a-c)*f,this._z=(r-s)*f}else if(n>o&&n>d){const f=2*Math.sqrt(1+n-o-d);this._w=(h-l)/f,this._x=.25*f,this._y=(s+r)/f,this._z=(a+c)/f}else if(o>d){const f=2*Math.sqrt(1+o-n-d);this._w=(a-c)/f,this._x=(s+r)/f,this._y=.25*f,this._z=(l+h)/f}else{const f=2*Math.sqrt(1+d-n-o);this._w=(r-s)/f,this._x=(a+c)/f,this._y=(l+h)/f,this._z=.25*f}return this._onChangeCallback(),this}setFromUnitVectors(e,t){let n=e.dot(t)+1;return n<1e-8?(n=0,Math.abs(e.x)>Math.abs(e.z)?(this._x=-e.y,this._y=e.x,this._z=0,this._w=n):(this._x=0,this._y=-e.z,this._z=e.y,this._w=n)):(this._x=e.y*t.z-e.z*t.y,this._y=e.z*t.x-e.x*t.z,this._z=e.x*t.y-e.y*t.x,this._w=n),this.normalize()}angleTo(e){return 2*Math.acos(Math.abs(tt(this.dot(e),-1,1)))}rotateTowards(e,t){const n=this.angleTo(e);if(n===0)return this;const s=Math.min(1,t/n);return this.slerp(e,s),this}identity(){return this.set(0,0,0,1)}invert(){return this.conjugate()}conjugate(){return this._x*=-1,this._y*=-1,this._z*=-1,this._onChangeCallback(),this}dot(e){return this._x*e._x+this._y*e._y+this._z*e._z+this._w*e._w}lengthSq(){return this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w}length(){return Math.sqrt(this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w)}normalize(){let e=this.length();return e===0?(this._x=0,this._y=0,this._z=0,this._w=1):(e=1/e,this._x=this._x*e,this._y=this._y*e,this._z=this._z*e,this._w=this._w*e),this._onChangeCallback(),this}multiply(e){return this.multiplyQuaternions(this,e)}premultiply(e){return this.multiplyQuaternions(e,this)}multiplyQuaternions(e,t){const n=e._x,s=e._y,a=e._z,r=e._w,o=t._x,l=t._y,c=t._z,h=t._w;return this._x=n*h+r*o+s*c-a*l,this._y=s*h+r*l+a*o-n*c,this._z=a*h+r*c+n*l-s*o,this._w=r*h-n*o-s*l-a*c,this._onChangeCallback(),this}slerp(e,t){let n=e._x,s=e._y,a=e._z,r=e._w,o=this.dot(e);o<0&&(n=-n,s=-s,a=-a,r=-r,o=-o);let l=1-t;if(o<.9995){const c=Math.acos(o),h=Math.sin(c);l=Math.sin(l*c)/h,t=Math.sin(t*c)/h,this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+a*t,this._w=this._w*l+r*t,this._onChangeCallback()}else this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+a*t,this._w=this._w*l+r*t,this.normalize();return this}slerpQuaternions(e,t,n){return this.copy(e).slerp(t,n)}random(){const e=2*Math.PI*Math.random(),t=2*Math.PI*Math.random(),n=Math.random(),s=Math.sqrt(1-n),a=Math.sqrt(n);return this.set(s*Math.sin(e),s*Math.cos(e),a*Math.sin(t),a*Math.cos(t))}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._w===this._w}fromArray(e,t=0){return this._x=e[t],this._y=e[t+1],this._z=e[t+2],this._w=e[t+3],this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._w,e}fromBufferAttribute(e,t){return this._x=e.getX(t),this._y=e.getY(t),this._z=e.getZ(t),this._w=e.getW(t),this._onChangeCallback(),this}toJSON(){return this.toArray()}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._w}}class N{static{this.prototype.isVector3=!0}constructor(e=0,t=0,n=0){this.x=e,this.y=t,this.z=n}set(e,t,n){return n===void 0&&(n=this.z),this.x=e,this.y=t,this.z=n,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;default:throw new Error("THREE.Vector3: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;default:throw new Error("THREE.Vector3: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this}multiplyVectors(e,t){return this.x=e.x*t.x,this.y=e.y*t.y,this.z=e.z*t.z,this}applyEuler(e){return this.applyQuaternion(Eu.setFromEuler(e))}applyAxisAngle(e,t){return this.applyQuaternion(Eu.setFromAxisAngle(e,t))}applyMatrix3(e){const t=this.x,n=this.y,s=this.z,a=e.elements;return this.x=a[0]*t+a[3]*n+a[6]*s,this.y=a[1]*t+a[4]*n+a[7]*s,this.z=a[2]*t+a[5]*n+a[8]*s,this}applyNormalMatrix(e){return this.applyMatrix3(e).normalize()}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,a=e.elements,r=1/(a[3]*t+a[7]*n+a[11]*s+a[15]);return this.x=(a[0]*t+a[4]*n+a[8]*s+a[12])*r,this.y=(a[1]*t+a[5]*n+a[9]*s+a[13])*r,this.z=(a[2]*t+a[6]*n+a[10]*s+a[14])*r,this}applyQuaternion(e){const t=this.x,n=this.y,s=this.z,a=e.x,r=e.y,o=e.z,l=e.w,c=2*(r*s-o*n),h=2*(o*t-a*s),d=2*(a*n-r*t);return this.x=t+l*c+r*d-o*h,this.y=n+l*h+o*c-a*d,this.z=s+l*d+a*h-r*c,this}project(e){return this.applyMatrix4(e.matrixWorldInverse).applyMatrix4(e.projectionMatrix)}unproject(e){return this.applyMatrix4(e.projectionMatrixInverse).applyMatrix4(e.matrixWorld)}transformDirection(e){const t=this.x,n=this.y,s=this.z,a=e.elements;return this.x=a[0]*t+a[4]*n+a[8]*s,this.y=a[1]*t+a[5]*n+a[9]*s,this.z=a[2]*t+a[6]*n+a[10]*s,this.normalize()}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this}divideScalar(e){return this.multiplyScalar(1/e)}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this}clamp(e,t){return this.x=tt(this.x,e.x,t.x),this.y=tt(this.y,e.y,t.y),this.z=tt(this.z,e.z,t.z),this}clampScalar(e,t){return this.x=tt(this.x,e,t),this.y=tt(this.y,e,t),this.z=tt(this.z,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(tt(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this}cross(e){return this.crossVectors(this,e)}crossVectors(e,t){const n=e.x,s=e.y,a=e.z,r=t.x,o=t.y,l=t.z;return this.x=s*l-a*o,this.y=a*r-n*l,this.z=n*o-s*r,this}projectOnVector(e){const t=e.lengthSq();if(t===0)return this.set(0,0,0);const n=e.dot(this)/t;return this.copy(e).multiplyScalar(n)}projectOnPlane(e){return Vl.copy(this).projectOnVector(e),this.sub(Vl)}reflect(e){return this.sub(Vl.copy(e).multiplyScalar(2*this.dot(e)))}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(tt(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y,s=this.z-e.z;return t*t+n*n+s*s}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)+Math.abs(this.z-e.z)}setFromSpherical(e){return this.setFromSphericalCoords(e.radius,e.phi,e.theta)}setFromSphericalCoords(e,t,n){const s=Math.sin(t)*e;return this.x=s*Math.sin(n),this.y=Math.cos(t)*e,this.z=s*Math.cos(n),this}setFromCylindrical(e){return this.setFromCylindricalCoords(e.radius,e.theta,e.y)}setFromCylindricalCoords(e,t,n){return this.x=e*Math.sin(t),this.y=n,this.z=e*Math.cos(t),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this}setFromMatrixScale(e){const t=this.setFromMatrixColumn(e,0).length(),n=this.setFromMatrixColumn(e,1).length(),s=this.setFromMatrixColumn(e,2).length();return this.x=t,this.y=n,this.z=s,this}setFromMatrixColumn(e,t){return this.fromArray(e.elements,t*4)}setFromMatrix3Column(e,t){return this.fromArray(e.elements,t*3)}setFromEuler(e){return this.x=e._x,this.y=e._y,this.z=e._z,this}setFromColor(e){return this.x=e.r,this.y=e.g,this.z=e.b,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this}randomDirection(){const e=Math.random()*Math.PI*2,t=Math.random()*2-1,n=Math.sqrt(1-t*t);return this.x=n*Math.cos(e),this.y=t,this.z=n*Math.sin(e),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z}}const Vl=new N,Eu=new Zn;class Ye{static{this.prototype.isMatrix3=!0}constructor(e,t,n,s,a,r,o,l,c){this.elements=[1,0,0,0,1,0,0,0,1],e!==void 0&&this.set(e,t,n,s,a,r,o,l,c)}set(e,t,n,s,a,r,o,l,c){const h=this.elements;return h[0]=e,h[1]=s,h[2]=o,h[3]=t,h[4]=a,h[5]=l,h[6]=n,h[7]=r,h[8]=c,this}identity(){return this.set(1,0,0,0,1,0,0,0,1),this}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],this}extractBasis(e,t,n){return e.setFromMatrix3Column(this,0),t.setFromMatrix3Column(this,1),n.setFromMatrix3Column(this,2),this}setFromMatrix4(e){const t=e.elements;return this.set(t[0],t[4],t[8],t[1],t[5],t[9],t[2],t[6],t[10]),this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,a=this.elements,r=n[0],o=n[3],l=n[6],c=n[1],h=n[4],d=n[7],u=n[2],f=n[5],g=n[8],b=s[0],m=s[3],p=s[6],x=s[1],y=s[4],v=s[7],S=s[2],T=s[5],_=s[8];return a[0]=r*b+o*x+l*S,a[3]=r*m+o*y+l*T,a[6]=r*p+o*v+l*_,a[1]=c*b+h*x+d*S,a[4]=c*m+h*y+d*T,a[7]=c*p+h*v+d*_,a[2]=u*b+f*x+g*S,a[5]=u*m+f*y+g*T,a[8]=u*p+f*v+g*_,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[3]*=e,t[6]*=e,t[1]*=e,t[4]*=e,t[7]*=e,t[2]*=e,t[5]*=e,t[8]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8];return t*r*h-t*o*c-n*a*h+n*o*l+s*a*c-s*r*l}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8],d=h*r-o*c,u=o*l-h*a,f=c*a-r*l,g=t*d+n*u+s*f;if(g===0)return this.set(0,0,0,0,0,0,0,0,0);const b=1/g;return e[0]=d*b,e[1]=(s*c-h*n)*b,e[2]=(o*n-s*r)*b,e[3]=u*b,e[4]=(h*t-s*l)*b,e[5]=(s*a-o*t)*b,e[6]=f*b,e[7]=(n*l-c*t)*b,e[8]=(r*t-n*a)*b,this}transpose(){let e;const t=this.elements;return e=t[1],t[1]=t[3],t[3]=e,e=t[2],t[2]=t[6],t[6]=e,e=t[5],t[5]=t[7],t[7]=e,this}getNormalMatrix(e){return this.setFromMatrix4(e).invert().transpose()}transposeIntoArray(e){const t=this.elements;return e[0]=t[0],e[1]=t[3],e[2]=t[6],e[3]=t[1],e[4]=t[4],e[5]=t[7],e[6]=t[2],e[7]=t[5],e[8]=t[8],this}setUvTransform(e,t,n,s,a,r,o){const l=Math.cos(a),c=Math.sin(a);return this.set(n*l,n*c,-n*(l*r+c*o)+r+e,-s*c,s*l,-s*(-c*r+l*o)+o+t,0,0,1),this}scale(e,t){return ma("Matrix3: .scale() is deprecated. Use .makeScale() instead."),this.premultiply(Wl.makeScale(e,t)),this}rotate(e){return ma("Matrix3: .rotate() is deprecated. Use .makeRotation() instead."),this.premultiply(Wl.makeRotation(-e)),this}translate(e,t){return ma("Matrix3: .translate() is deprecated. Use .makeTranslation() instead."),this.premultiply(Wl.makeTranslation(e,t)),this}makeTranslation(e,t){return e.isVector2?this.set(1,0,e.x,0,1,e.y,0,0,1):this.set(1,0,e,0,1,t,0,0,1),this}makeRotation(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,n,t,0,0,0,1),this}makeScale(e,t){return this.set(e,0,0,0,t,0,0,0,1),this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<9;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<9;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e}clone(){return new this.constructor().fromArray(this.elements)}}const Wl=new Ye,Au=new Ye().set(.4123908,.3575843,.1804808,.212639,.7151687,.0721923,.0193308,.1191948,.9505322),Ru=new Ye().set(3.2409699,-1.5373832,-.4986108,-.9692436,1.8759675,.0415551,.0556301,-.203977,1.0569715);function tb(){const i={enabled:!0,workingColorSpace:En,spaces:{},convert:function(s,a,r){return this.enabled===!1||a===r||!a||!r||(this.spaces[a].transfer===_t&&(s.r=Xi(s.r),s.g=Xi(s.g),s.b=Xi(s.b)),this.spaces[a].primaries!==this.spaces[r].primaries&&(s.applyMatrix3(this.spaces[a].toXYZ),s.applyMatrix3(this.spaces[r].fromXYZ)),this.spaces[r].transfer===_t&&(s.r=ga(s.r),s.g=ga(s.g),s.b=ga(s.b))),s},workingToColorSpace:function(s,a){return this.convert(s,this.workingColorSpace,a)},colorSpaceToWorking:function(s,a){return this.convert(s,a,this.workingColorSpace)},getPrimaries:function(s){return this.spaces[s].primaries},getTransfer:function(s){return s===rs?sl:this.spaces[s].transfer},getToneMappingMode:function(s){return this.spaces[s].outputColorSpaceConfig.toneMappingMode||"standard"},getLuminanceCoefficients:function(s,a=this.workingColorSpace){return s.fromArray(this.spaces[a].luminanceCoefficients)},define:function(s){Object.assign(this.spaces,s)},_getMatrix:function(s,a,r){return s.copy(this.spaces[r].fromXYZ).multiply(this.spaces[a].toXYZ)},_getDrawingBufferColorSpace:function(s){return this.spaces[s].outputColorSpaceConfig.drawingBufferColorSpace},_getUnpackColorSpace:function(s=this.workingColorSpace){return this.spaces[s].workingColorSpaceConfig.unpackColorSpace}},e=[.64,.33,.3,.6,.15,.06],t=[.2126,.7152,.0722],n=[.3127,.329];return i.define({[En]:{primaries:e,whitePoint:n,transfer:sl,toXYZ:Au,fromXYZ:Ru,luminanceCoefficients:t,workingColorSpaceConfig:{unpackColorSpace:Lt},outputColorSpaceConfig:{drawingBufferColorSpace:Lt}},[Lt]:{primaries:e,whitePoint:n,transfer:_t,toXYZ:Au,fromXYZ:Ru,luminanceCoefficients:t,outputColorSpaceConfig:{drawingBufferColorSpace:Lt}}}),i}const st=tb();function Xi(i){return i<.04045?i*.0773993808:Math.pow(i*.9478672986+.0521327014,2.4)}function ga(i){return i<.0031308?i*12.92:1.055*Math.pow(i,.41666)-.055}let Gs;class nb{static getDataURL(e,t="image/png"){if(/^data:/i.test(e.src)||typeof HTMLCanvasElement>"u")return e.src;let n;if(e instanceof HTMLCanvasElement)n=e;else{Gs===void 0&&(Gs=Cr("canvas")),Gs.width=e.width,Gs.height=e.height;const s=Gs.getContext("2d");e instanceof ImageData?s.putImageData(e,0,0):s.drawImage(e,0,0,e.width,e.height),n=Gs}return n.toDataURL(t)}static sRGBToLinear(e){if(typeof HTMLImageElement<"u"&&e instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&e instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&e instanceof ImageBitmap){const t=Cr("canvas");t.width=e.width,t.height=e.height;const n=t.getContext("2d");n.drawImage(e,0,0,e.width,e.height);const s=n.getImageData(0,0,e.width,e.height),a=s.data;for(let r=0;r<a.length;r++)a[r]=Xi(a[r]/255)*255;return n.putImageData(s,0,0),t}else if(e.data){const t=e.data.slice(0);for(let n=0;n<t.length;n++)t instanceof Uint8Array||t instanceof Uint8ClampedArray?t[n]=Math.floor(Xi(t[n]/255)*255):t[n]=Xi(t[n]);return{data:t,width:e.width,height:e.height}}else return Ne("ImageUtils.sRGBToLinear(): Unsupported image type. No color space conversion applied."),e}}let ib=0;class gd{constructor(e=null){this.isTextureSource=!0,Object.defineProperty(this,"id",{value:ib++}),this.uuid=Mi(),this.data=e,this.dataReady=!0,this.version=0}getSize(e){const t=this.data;return typeof HTMLVideoElement<"u"&&t instanceof HTMLVideoElement?e.set(t.videoWidth,t.videoHeight,0):typeof VideoFrame<"u"&&t instanceof VideoFrame?e.set(t.displayWidth,t.displayHeight,0):t!==null?e.set(t.width||0,t.height||0,t.depth||0):e.set(0,0,0),e}set needsUpdate(e){e===!0&&this.version++}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.images[this.uuid]!==void 0)return e.images[this.uuid];const n={uuid:this.uuid,url:""},s=this.data;if(s!==null){let a;if(Array.isArray(s)){a=[];for(let r=0,o=s.length;r<o;r++)s[r].isDataTexture?a.push(ql(s[r].image)):a.push(ql(s[r]))}else a=ql(s);n.url=a}return t||(e.images[this.uuid]=n),n}}function ql(i){return typeof HTMLImageElement<"u"&&i instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&i instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&i instanceof ImageBitmap?nb.getDataURL(i):i.data?{data:Array.from(i.data),width:i.width,height:i.height,type:i.data.constructor.name}:(Ne("Texture: Unable to serialize Texture."),{})}let sb=0;const Xl=new N;class Bt extends us{constructor(e=Bt.DEFAULT_IMAGE,t=Bt.DEFAULT_MAPPING,n=Un,s=Un,a=Nt,r=si,o=Xn,l=Mn,c=Bt.DEFAULT_ANISOTROPY,h=rs){super(),this.isTexture=!0,Object.defineProperty(this,"id",{value:sb++}),this.uuid=Mi(),this.name="",this.source=new gd(e),this.mipmaps=[],this.mapping=t,this.channel=0,this.wrapS=n,this.wrapT=s,this.magFilter=a,this.minFilter=r,this.anisotropy=c,this.format=o,this.internalFormat=null,this.type=l,this.offset=new Ee(0,0),this.repeat=new Ee(1,1),this.center=new Ee(0,0),this.rotation=0,this.matrixAutoUpdate=!0,this.matrix=new Ye,this.generateMipmaps=!0,this.mipmapsAutoUpdate=!0,this.premultiplyAlpha=!1,this.flipY=!0,this.unpackAlignment=4,this.colorSpace=h,this.userData={},this.updateRanges=[],this.version=0,this.onUpdate=null,this.renderTarget=null,this.isRenderTargetTexture=!1,this.isArrayTexture=!!(e&&e.depth&&e.depth>1),this.pmremVersion=0,this.isPMREMTexture=!1,this.normalized=!1}get width(){return this.source.getSize(Xl).x}get height(){return this.source.getSize(Xl).y}get depth(){return this.source.getSize(Xl).z}get image(){return this.source.data}set image(e){this.source.data=e}updateMatrix(){this.matrix.setUvTransform(this.offset.x,this.offset.y,this.repeat.x,this.repeat.y,this.rotation,this.center.x,this.center.y)}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}clone(){return new this.constructor().copy(this)}copy(e){return this.name=e.name,this.source=e.source,this.mipmaps=e.mipmaps.slice(0),this.mapping=e.mapping,this.channel=e.channel,this.wrapS=e.wrapS,this.wrapT=e.wrapT,this.magFilter=e.magFilter,this.minFilter=e.minFilter,this.anisotropy=e.anisotropy,this.format=e.format,this.internalFormat=e.internalFormat,this.type=e.type,this.normalized=e.normalized,this.offset.copy(e.offset),this.repeat.copy(e.repeat),this.center.copy(e.center),this.rotation=e.rotation,this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrix.copy(e.matrix),this.generateMipmaps=e.generateMipmaps,this.mipmapsAutoUpdate=e.mipmapsAutoUpdate,this.premultiplyAlpha=e.premultiplyAlpha,this.flipY=e.flipY,this.unpackAlignment=e.unpackAlignment,this.colorSpace=e.colorSpace,this.renderTarget=e.renderTarget,this.isRenderTargetTexture=e.isRenderTargetTexture,this.isPMREMTexture=e.isPMREMTexture,this.isArrayTexture=e.isArrayTexture,this.userData=JSON.parse(JSON.stringify(e.userData)),this.needsUpdate=!0,this}setValues(e){for(const t in e){const n=e[t];if(n===void 0){Ne(`Texture.setValues(): parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Ne(`Texture.setValues(): property '${t}' does not exist.`);continue}s&&n&&s.isVector2&&n.isVector2||s&&n&&s.isVector3&&n.isVector3||s&&n&&s.isMatrix3&&n.isMatrix3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.textures[this.uuid]!==void 0)return e.textures[this.uuid];const n={metadata:{version:4.7,type:"Texture",generator:"Texture.toJSON"},uuid:this.uuid,name:this.name,image:this.source.toJSON(e).uuid,mapping:this.mapping,channel:this.channel,repeat:[this.repeat.x,this.repeat.y],offset:[this.offset.x,this.offset.y],center:[this.center.x,this.center.y],rotation:this.rotation,wrap:[this.wrapS,this.wrapT],format:this.format,internalFormat:this.internalFormat,type:this.type,normalized:this.normalized,colorSpace:this.colorSpace,minFilter:this.minFilter,magFilter:this.magFilter,anisotropy:this.anisotropy,flipY:this.flipY,generateMipmaps:this.generateMipmaps,mipmapsAutoUpdate:this.mipmapsAutoUpdate,premultiplyAlpha:this.premultiplyAlpha,unpackAlignment:this.unpackAlignment};return Object.keys(this.userData).length>0&&(n.userData=this.userData),t||(e.textures[this.uuid]=n),n}dispose(){this.dispatchEvent({type:"dispose"})}transformUv(e){if(this.mapping!==Jp)return e;if(e.applyMatrix3(this.matrix),e.x<0||e.x>1)switch(this.wrapS){case Jn:e.x=e.x-Math.floor(e.x);break;case Un:e.x=e.x<0?0:1;break;case wr:Math.abs(Math.floor(e.x)%2)===1?e.x=Math.ceil(e.x)-e.x:e.x=e.x-Math.floor(e.x);break}if(e.y<0||e.y>1)switch(this.wrapT){case Jn:e.y=e.y-Math.floor(e.y);break;case Un:e.y=e.y<0?0:1;break;case wr:Math.abs(Math.floor(e.y)%2)===1?e.y=Math.ceil(e.y)-e.y:e.y=e.y-Math.floor(e.y);break}return this.flipY&&(e.y=1-e.y),e}set needsUpdate(e){e===!0&&(this.version++,this.source.needsUpdate=!0)}set needsPMREMUpdate(e){e===!0&&this.pmremVersion++}}Bt.DEFAULT_IMAGE=null;Bt.DEFAULT_MAPPING=Jp;Bt.DEFAULT_ANISOTROPY=1;class Tt{static{this.prototype.isVector4=!0}constructor(e=0,t=0,n=0,s=1){this.x=e,this.y=t,this.z=n,this.w=s}get width(){return this.z}set width(e){this.z=e}get height(){return this.w}set height(e){this.w=e}set(e,t,n,s){return this.x=e,this.y=t,this.z=n,this.w=s,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this.w=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setW(e){return this.w=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;case 3:this.w=t;break;default:throw new Error("THREE.Vector4: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;case 3:return this.w;default:throw new Error("THREE.Vector4: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z,this.w)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this.w=e.w!==void 0?e.w:1,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this.w+=e.w,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this.w+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this.w=e.w+t.w,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this.w+=e.w*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this.w-=e.w,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this.w-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this.w=e.w-t.w,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this.w*=e.w,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this.w*=e,this}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,a=this.w,r=e.elements;return this.x=r[0]*t+r[4]*n+r[8]*s+r[12]*a,this.y=r[1]*t+r[5]*n+r[9]*s+r[13]*a,this.z=r[2]*t+r[6]*n+r[10]*s+r[14]*a,this.w=r[3]*t+r[7]*n+r[11]*s+r[15]*a,this}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this.w/=e.w,this}divideScalar(e){return this.multiplyScalar(1/e)}setAxisAngleFromQuaternion(e){this.w=2*Math.acos(e.w);const t=Math.sqrt(1-e.w*e.w);return t<1e-4?(this.x=1,this.y=0,this.z=0):(this.x=e.x/t,this.y=e.y/t,this.z=e.z/t),this}setAxisAngleFromRotationMatrix(e){let t,n,s,a;const l=e.elements,c=l[0],h=l[4],d=l[8],u=l[1],f=l[5],g=l[9],b=l[2],m=l[6],p=l[10];if(Math.abs(h-u)<.01&&Math.abs(d-b)<.01&&Math.abs(g-m)<.01){if(Math.abs(h+u)<.1&&Math.abs(d+b)<.1&&Math.abs(g+m)<.1&&Math.abs(c+f+p-3)<.1)return this.set(1,0,0,0),this;t=Math.PI;const y=(c+1)/2,v=(f+1)/2,S=(p+1)/2,T=(h+u)/4,_=(d+b)/4,M=(g+m)/4;return y>v&&y>S?y<.01?(n=0,s=.707106781,a=.707106781):(n=Math.sqrt(y),s=T/n,a=_/n):v>S?v<.01?(n=.707106781,s=0,a=.707106781):(s=Math.sqrt(v),n=T/s,a=M/s):S<.01?(n=.707106781,s=.707106781,a=0):(a=Math.sqrt(S),n=_/a,s=M/a),this.set(n,s,a,t),this}let x=Math.sqrt((m-g)*(m-g)+(d-b)*(d-b)+(u-h)*(u-h));return Math.abs(x)<.001&&(x=1),this.x=(m-g)/x,this.y=(d-b)/x,this.z=(u-h)/x,this.w=Math.acos((c+f+p-1)/2),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this.w=t[15],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this.w=Math.min(this.w,e.w),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this.w=Math.max(this.w,e.w),this}clamp(e,t){return this.x=tt(this.x,e.x,t.x),this.y=tt(this.y,e.y,t.y),this.z=tt(this.z,e.z,t.z),this.w=tt(this.w,e.w,t.w),this}clampScalar(e,t){return this.x=tt(this.x,e,t),this.y=tt(this.y,e,t),this.z=tt(this.z,e,t),this.w=tt(this.w,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(tt(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this.w=Math.floor(this.w),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this.w=Math.ceil(this.w),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this.w=Math.round(this.w),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this.w=Math.trunc(this.w),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this.w=-this.w,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z+this.w*e.w}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)+Math.abs(this.w)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this.w+=(e.w-this.w)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this.w=e.w+(t.w-e.w)*n,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z&&e.w===this.w}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this.w=e[t+3],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e[t+3]=this.w,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this.w=e.getW(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this.w=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z,yield this.w}}class ab extends us{constructor(e=1,t=1,n={}){super(),n=Object.assign({generateMipmaps:!1,internalFormat:null,minFilter:Nt,depthBuffer:!0,stencilBuffer:!1,resolveColorBuffer:!0,resolveDepthBuffer:!0,resolveStencilBuffer:!0,storeMultisampledColorBuffer:!0,storeMultisampledDepthBuffer:!0,storeMultisampledStencilBuffer:!0,depthTexture:null,samples:0,count:1,depth:1,multiview:!1,useArrayDepthTexture:!1},n),this.isRenderTarget=!0,this.width=e,this.height=t,this.depth=n.depth,this.scissor=new Tt(0,0,e,t),this.scissorTest=!1,this.viewport=new Tt(0,0,e,t),this.textures=[];const s=n.count;for(let a=0;a<s;a++)this.textures[a]=new Bt({width:e,height:t,depth:n.depth}),this.textures[a].isRenderTargetTexture=!0,this.textures[a].renderTarget=this;this._setTextureOptions(n),this.depthBuffer=n.depthBuffer,this.stencilBuffer=n.stencilBuffer,this.resolveColorBuffer=n.resolveColorBuffer,this.resolveDepthBuffer=n.resolveDepthBuffer,this.resolveStencilBuffer=n.resolveStencilBuffer,this.storeMultisampledColorBuffer=n.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=n.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=n.storeMultisampledStencilBuffer,this._depthTexture=null,this.depthTexture=n.depthTexture,this.samples=n.samples,this.multiview=n.multiview,this.useArrayDepthTexture=n.useArrayDepthTexture}_setTextureOptions(e={}){const t={minFilter:Nt,generateMipmaps:!1,flipY:!1,internalFormat:null};e.mapping!==void 0&&(t.mapping=e.mapping),e.wrapS!==void 0&&(t.wrapS=e.wrapS),e.wrapT!==void 0&&(t.wrapT=e.wrapT),e.wrapR!==void 0&&(t.wrapR=e.wrapR),e.magFilter!==void 0&&(t.magFilter=e.magFilter),e.minFilter!==void 0&&(t.minFilter=e.minFilter),e.format!==void 0&&(t.format=e.format),e.type!==void 0&&(t.type=e.type),e.anisotropy!==void 0&&(t.anisotropy=e.anisotropy),e.colorSpace!==void 0&&(t.colorSpace=e.colorSpace),e.flipY!==void 0&&(t.flipY=e.flipY),e.generateMipmaps!==void 0&&(t.generateMipmaps=e.generateMipmaps),e.mipmapsAutoUpdate!==void 0&&(t.mipmapsAutoUpdate=e.mipmapsAutoUpdate),e.internalFormat!==void 0&&(t.internalFormat=e.internalFormat);for(let n=0;n<this.textures.length;n++)this.textures[n].setValues(t)}get texture(){return this.textures[0]}set texture(e){this.textures[0]=e}set depthTexture(e){this._depthTexture!==null&&this._depthTexture.renderTarget===this&&(this._depthTexture.renderTarget=null),e!==null&&e.renderTarget===null&&(e.renderTarget=this),this._depthTexture=e}get depthTexture(){return this._depthTexture}setSize(e,t,n=1){if(this.width!==e||this.height!==t||this.depth!==n){this.width=e,this.height=t,this.depth=n;for(let s=0,a=this.textures.length;s<a;s++)this.textures[s].image.width=e,this.textures[s].image.height=t,this.textures[s].image.depth=n,this.textures[s].isData3DTexture!==!0&&(this.textures[s].isArrayTexture=this.textures[s].image.depth>1);this.dispose()}this.viewport.set(0,0,e,t),this.scissor.set(0,0,e,t)}clone(){return new this.constructor().copy(this)}copy(e){this.width=e.width,this.height=e.height,this.depth=e.depth,this.scissor.copy(e.scissor),this.scissorTest=e.scissorTest,this.viewport.copy(e.viewport),this.textures.length=0;for(let t=0,n=e.textures.length;t<n;t++){this.textures[t]=e.textures[t].clone(),this.textures[t].isRenderTargetTexture=!0,this.textures[t].renderTarget=this;const s=Object.assign({},e.textures[t].image);this.textures[t].source=new gd(s)}if(this.depthBuffer=e.depthBuffer,this.stencilBuffer=e.stencilBuffer,this.resolveColorBuffer=e.resolveColorBuffer,this.resolveDepthBuffer=e.resolveDepthBuffer,this.resolveStencilBuffer=e.resolveStencilBuffer,this.storeMultisampledColorBuffer=e.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=e.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=e.storeMultisampledStencilBuffer,e.depthTexture!==null)if(e.depthTexture.renderTarget===e){const t=e.depthTexture.clone();t.renderTarget=null,this.depthTexture=t}else this.depthTexture=e.depthTexture;else this.depthTexture=null;return this.samples=e.samples,this.multiview=e.multiview,this.useArrayDepthTexture=e.useArrayDepthTexture,this}dispose(){this.dispatchEvent({type:"dispose"})}}class _n extends ab{constructor(e=1,t=1,n={}){super(e,t,n),this.isWebGLRenderTarget=!0}}class um extends Bt{constructor(e=null,t=1,n=1,s=1){super(null),this.isDataArrayTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=Ft,this.minFilter=Ft,this.wrapR=Un,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1,this.layerUpdates=new Set}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}addLayerUpdate(e){this.layerUpdates.add(e)}clearLayerUpdates(){this.layerUpdates.clear()}}class rb extends Bt{constructor(e=null,t=1,n=1,s=1){super(null),this.isData3DTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=Ft,this.minFilter=Ft,this.wrapR=Un,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}}class Xe{static{this.prototype.isMatrix4=!0}constructor(e,t,n,s,a,r,o,l,c,h,d,u,f,g,b,m){this.elements=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],e!==void 0&&this.set(e,t,n,s,a,r,o,l,c,h,d,u,f,g,b,m)}set(e,t,n,s,a,r,o,l,c,h,d,u,f,g,b,m){const p=this.elements;return p[0]=e,p[4]=t,p[8]=n,p[12]=s,p[1]=a,p[5]=r,p[9]=o,p[13]=l,p[2]=c,p[6]=h,p[10]=d,p[14]=u,p[3]=f,p[7]=g,p[11]=b,p[15]=m,this}identity(){return this.set(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1),this}clone(){return new Xe().fromArray(this.elements)}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],t[9]=n[9],t[10]=n[10],t[11]=n[11],t[12]=n[12],t[13]=n[13],t[14]=n[14],t[15]=n[15],this}copyPosition(e){const t=this.elements,n=e.elements;return t[12]=n[12],t[13]=n[13],t[14]=n[14],this}setFromMatrix3(e){const t=e.elements;return this.set(t[0],t[3],t[6],0,t[1],t[4],t[7],0,t[2],t[5],t[8],0,0,0,0,1),this}extractBasis(e,t,n){return this.determinantAffine()===0?(e.set(1,0,0),t.set(0,1,0),n.set(0,0,1),this):(e.setFromMatrixColumn(this,0),t.setFromMatrixColumn(this,1),n.setFromMatrixColumn(this,2),this)}makeBasis(e,t,n){return this.set(e.x,t.x,n.x,0,e.y,t.y,n.y,0,e.z,t.z,n.z,0,0,0,0,1),this}extractRotation(e){if(e.determinantAffine()===0)return this.identity();const t=this.elements,n=e.elements,s=1/Hs.setFromMatrixColumn(e,0).length(),a=1/Hs.setFromMatrixColumn(e,1).length(),r=1/Hs.setFromMatrixColumn(e,2).length();return t[0]=n[0]*s,t[1]=n[1]*s,t[2]=n[2]*s,t[3]=0,t[4]=n[4]*a,t[5]=n[5]*a,t[6]=n[6]*a,t[7]=0,t[8]=n[8]*r,t[9]=n[9]*r,t[10]=n[10]*r,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromEuler(e){const t=this.elements,n=e.x,s=e.y,a=e.z,r=Math.cos(n),o=Math.sin(n),l=Math.cos(s),c=Math.sin(s),h=Math.cos(a),d=Math.sin(a);if(e.order==="XYZ"){const u=r*h,f=r*d,g=o*h,b=o*d;t[0]=l*h,t[4]=-l*d,t[8]=c,t[1]=f+g*c,t[5]=u-b*c,t[9]=-o*l,t[2]=b-u*c,t[6]=g+f*c,t[10]=r*l}else if(e.order==="YXZ"){const u=l*h,f=l*d,g=c*h,b=c*d;t[0]=u+b*o,t[4]=g*o-f,t[8]=r*c,t[1]=r*d,t[5]=r*h,t[9]=-o,t[2]=f*o-g,t[6]=b+u*o,t[10]=r*l}else if(e.order==="ZXY"){const u=l*h,f=l*d,g=c*h,b=c*d;t[0]=u-b*o,t[4]=-r*d,t[8]=g+f*o,t[1]=f+g*o,t[5]=r*h,t[9]=b-u*o,t[2]=-r*c,t[6]=o,t[10]=r*l}else if(e.order==="ZYX"){const u=r*h,f=r*d,g=o*h,b=o*d;t[0]=l*h,t[4]=g*c-f,t[8]=u*c+b,t[1]=l*d,t[5]=b*c+u,t[9]=f*c-g,t[2]=-c,t[6]=o*l,t[10]=r*l}else if(e.order==="YZX"){const u=r*l,f=r*c,g=o*l,b=o*c;t[0]=l*h,t[4]=b-u*d,t[8]=g*d+f,t[1]=d,t[5]=r*h,t[9]=-o*h,t[2]=-c*h,t[6]=f*d+g,t[10]=u-b*d}else if(e.order==="XZY"){const u=r*l,f=r*c,g=o*l,b=o*c;t[0]=l*h,t[4]=-d,t[8]=c*h,t[1]=u*d+b,t[5]=r*h,t[9]=f*d-g,t[2]=g*d-f,t[6]=o*h,t[10]=b*d+u}return t[3]=0,t[7]=0,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromQuaternion(e){return this.compose(ob,e,lb)}lookAt(e,t,n){const s=this.elements;return An.subVectors(e,t),An.lengthSq()===0&&(An.z=1),An.normalize(),$i.crossVectors(n,An),$i.lengthSq()===0&&(Math.abs(n.z)===1?An.x+=1e-4:An.z+=1e-4,An.normalize(),$i.crossVectors(n,An)),$i.normalize(),Xr.crossVectors(An,$i),s[0]=$i.x,s[4]=Xr.x,s[8]=An.x,s[1]=$i.y,s[5]=Xr.y,s[9]=An.y,s[2]=$i.z,s[6]=Xr.z,s[10]=An.z,this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,a=this.elements,r=n[0],o=n[4],l=n[8],c=n[12],h=n[1],d=n[5],u=n[9],f=n[13],g=n[2],b=n[6],m=n[10],p=n[14],x=n[3],y=n[7],v=n[11],S=n[15],T=s[0],_=s[4],M=s[8],D=s[12],A=s[1],R=s[5],L=s[9],F=s[13],C=s[2],k=s[6],z=s[10],H=s[14],J=s[3],G=s[7],j=s[11],ee=s[15];return a[0]=r*T+o*A+l*C+c*J,a[4]=r*_+o*R+l*k+c*G,a[8]=r*M+o*L+l*z+c*j,a[12]=r*D+o*F+l*H+c*ee,a[1]=h*T+d*A+u*C+f*J,a[5]=h*_+d*R+u*k+f*G,a[9]=h*M+d*L+u*z+f*j,a[13]=h*D+d*F+u*H+f*ee,a[2]=g*T+b*A+m*C+p*J,a[6]=g*_+b*R+m*k+p*G,a[10]=g*M+b*L+m*z+p*j,a[14]=g*D+b*F+m*H+p*ee,a[3]=x*T+y*A+v*C+S*J,a[7]=x*_+y*R+v*k+S*G,a[11]=x*M+y*L+v*z+S*j,a[15]=x*D+y*F+v*H+S*ee,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[4]*=e,t[8]*=e,t[12]*=e,t[1]*=e,t[5]*=e,t[9]*=e,t[13]*=e,t[2]*=e,t[6]*=e,t[10]*=e,t[14]*=e,t[3]*=e,t[7]*=e,t[11]*=e,t[15]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[4],s=e[8],a=e[12],r=e[1],o=e[5],l=e[9],c=e[13],h=e[2],d=e[6],u=e[10],f=e[14],g=e[3],b=e[7],m=e[11],p=e[15],x=l*f-c*u,y=o*f-c*d,v=o*u-l*d,S=r*f-c*h,T=r*u-l*h,_=r*d-o*h;return t*(b*x-m*y+p*v)-n*(g*x-m*S+p*T)+s*(g*y-b*S+p*_)-a*(g*v-b*T+m*_)}determinantAffine(){const e=this.elements,t=e[0],n=e[4],s=e[8],a=e[1],r=e[5],o=e[9],l=e[2],c=e[6],h=e[10];return t*(r*h-o*c)-n*(a*h-o*l)+s*(a*c-r*l)}transpose(){const e=this.elements;let t;return t=e[1],e[1]=e[4],e[4]=t,t=e[2],e[2]=e[8],e[8]=t,t=e[6],e[6]=e[9],e[9]=t,t=e[3],e[3]=e[12],e[12]=t,t=e[7],e[7]=e[13],e[13]=t,t=e[11],e[11]=e[14],e[14]=t,this}setPosition(e,t,n){const s=this.elements;return e.isVector3?(s[12]=e.x,s[13]=e.y,s[14]=e.z):(s[12]=e,s[13]=t,s[14]=n),this}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8],d=e[9],u=e[10],f=e[11],g=e[12],b=e[13],m=e[14],p=e[15],x=t*o-n*r,y=t*l-s*r,v=t*c-a*r,S=n*l-s*o,T=n*c-a*o,_=s*c-a*l,M=h*b-d*g,D=h*m-u*g,A=h*p-f*g,R=d*m-u*b,L=d*p-f*b,F=u*p-f*m,C=x*F-y*L+v*R+S*A-T*D+_*M;if(C===0)return this.set(0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0);const k=1/C;return e[0]=(o*F-l*L+c*R)*k,e[1]=(s*L-n*F-a*R)*k,e[2]=(b*_-m*T+p*S)*k,e[3]=(u*T-d*_-f*S)*k,e[4]=(l*A-r*F-c*D)*k,e[5]=(t*F-s*A+a*D)*k,e[6]=(m*v-g*_-p*y)*k,e[7]=(h*_-u*v+f*y)*k,e[8]=(r*L-o*A+c*M)*k,e[9]=(n*A-t*L-a*M)*k,e[10]=(g*T-b*v+p*x)*k,e[11]=(d*v-h*T-f*x)*k,e[12]=(o*D-r*R-l*M)*k,e[13]=(t*R-n*D+s*M)*k,e[14]=(b*y-g*S-m*x)*k,e[15]=(h*S-d*y+u*x)*k,this}scale(e){const t=this.elements,n=e.x,s=e.y,a=e.z;return t[0]*=n,t[4]*=s,t[8]*=a,t[1]*=n,t[5]*=s,t[9]*=a,t[2]*=n,t[6]*=s,t[10]*=a,t[3]*=n,t[7]*=s,t[11]*=a,this}getMaxScaleOnAxis(){const e=this.elements,t=e[0]*e[0]+e[1]*e[1]+e[2]*e[2],n=e[4]*e[4]+e[5]*e[5]+e[6]*e[6],s=e[8]*e[8]+e[9]*e[9]+e[10]*e[10];return Math.sqrt(Math.max(t,n,s))}makeTranslation(e,t,n){return e.isVector3?this.set(1,0,0,e.x,0,1,0,e.y,0,0,1,e.z,0,0,0,1):this.set(1,0,0,e,0,1,0,t,0,0,1,n,0,0,0,1),this}makeRotationX(e){const t=Math.cos(e),n=Math.sin(e);return this.set(1,0,0,0,0,t,-n,0,0,n,t,0,0,0,0,1),this}makeRotationY(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,0,n,0,0,1,0,0,-n,0,t,0,0,0,0,1),this}makeRotationZ(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,0,n,t,0,0,0,0,1,0,0,0,0,1),this}makeRotationAxis(e,t){const n=Math.cos(t),s=Math.sin(t),a=1-n,r=e.x,o=e.y,l=e.z,c=a*r,h=a*o;return this.set(c*r+n,c*o-s*l,c*l+s*o,0,c*o+s*l,h*o+n,h*l-s*r,0,c*l-s*o,h*l+s*r,a*l*l+n,0,0,0,0,1),this}makeScale(e,t,n){return this.set(e,0,0,0,0,t,0,0,0,0,n,0,0,0,0,1),this}makeShear(e,t,n,s,a,r){return this.set(1,n,a,0,e,1,r,0,t,s,1,0,0,0,0,1),this}compose(e,t,n){const s=this.elements,a=t._x,r=t._y,o=t._z,l=t._w,c=a+a,h=r+r,d=o+o,u=a*c,f=a*h,g=a*d,b=r*h,m=r*d,p=o*d,x=l*c,y=l*h,v=l*d,S=n.x,T=n.y,_=n.z;return s[0]=(1-(b+p))*S,s[1]=(f+v)*S,s[2]=(g-y)*S,s[3]=0,s[4]=(f-v)*T,s[5]=(1-(u+p))*T,s[6]=(m+x)*T,s[7]=0,s[8]=(g+y)*_,s[9]=(m-x)*_,s[10]=(1-(u+b))*_,s[11]=0,s[12]=e.x,s[13]=e.y,s[14]=e.z,s[15]=1,this}decompose(e,t,n){const s=this.elements;e.x=s[12],e.y=s[13],e.z=s[14];const a=this.determinantAffine();if(a===0)return n.set(1,1,1),t.identity(),this;let r=Hs.set(s[0],s[1],s[2]).length();const o=Hs.set(s[4],s[5],s[6]).length(),l=Hs.set(s[8],s[9],s[10]).length();a<0&&(r=-r),ei.copy(this);const c=1/r,h=1/o,d=1/l;return ei.elements[0]*=c,ei.elements[1]*=c,ei.elements[2]*=c,ei.elements[4]*=h,ei.elements[5]*=h,ei.elements[6]*=h,ei.elements[8]*=d,ei.elements[9]*=d,ei.elements[10]*=d,t.setFromRotationMatrix(ei),n.x=r,n.y=o,n.z=l,this}makePerspective(e,t,n,s,a,r,o=ai,l=!1){const c=this.elements,h=2*a/(t-e),d=2*a/(n-s),u=(t+e)/(t-e),f=(n+s)/(n-s);let g,b;if(l)g=a/(r-a),b=r*a/(r-a);else if(o===ai)g=-(r+a)/(r-a),b=-2*r*a/(r-a);else if(o===Rr)g=-r/(r-a),b=-r*a/(r-a);else throw new Error("THREE.Matrix4.makePerspective(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=u,c[12]=0,c[1]=0,c[5]=d,c[9]=f,c[13]=0,c[2]=0,c[6]=0,c[10]=g,c[14]=b,c[3]=0,c[7]=0,c[11]=-1,c[15]=0,this}makeOrthographic(e,t,n,s,a,r,o=ai,l=!1){const c=this.elements,h=2/(t-e),d=2/(n-s),u=-(t+e)/(t-e),f=-(n+s)/(n-s);let g,b;if(l)g=1/(r-a),b=r/(r-a);else if(o===ai)g=-2/(r-a),b=-(r+a)/(r-a);else if(o===Rr)g=-1/(r-a),b=-a/(r-a);else throw new Error("THREE.Matrix4.makeOrthographic(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=0,c[12]=u,c[1]=0,c[5]=d,c[9]=0,c[13]=f,c[2]=0,c[6]=0,c[10]=g,c[14]=b,c[3]=0,c[7]=0,c[11]=0,c[15]=1,this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<16;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<16;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e[t+9]=n[9],e[t+10]=n[10],e[t+11]=n[11],e[t+12]=n[12],e[t+13]=n[13],e[t+14]=n[14],e[t+15]=n[15],e}}const Hs=new N,ei=new Xe,ob=new N(0,0,0),lb=new N(1,1,1),$i=new N,Xr=new N,An=new N,Cu=new Xe,Pu=new Zn;class hs{constructor(e=0,t=0,n=0,s=hs.DEFAULT_ORDER){this.isEuler=!0,this._x=e,this._y=t,this._z=n,this._order=s}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get order(){return this._order}set order(e){this._order=e,this._onChangeCallback()}set(e,t,n,s=this._order){return this._x=e,this._y=t,this._z=n,this._order=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._order)}copy(e){return this._x=e._x,this._y=e._y,this._z=e._z,this._order=e._order,this._onChangeCallback(),this}setFromRotationMatrix(e,t=this._order,n=!0){const s=e.elements,a=s[0],r=s[4],o=s[8],l=s[1],c=s[5],h=s[9],d=s[2],u=s[6],f=s[10];switch(t){case"XYZ":this._y=Math.asin(tt(o,-1,1)),Math.abs(o)<.9999999?(this._x=Math.atan2(-h,f),this._z=Math.atan2(-r,a)):(this._x=Math.atan2(u,c),this._z=0);break;case"YXZ":this._x=Math.asin(-tt(h,-1,1)),Math.abs(h)<.9999999?(this._y=Math.atan2(o,f),this._z=Math.atan2(l,c)):(this._y=Math.atan2(-d,a),this._z=0);break;case"ZXY":this._x=Math.asin(tt(u,-1,1)),Math.abs(u)<.9999999?(this._y=Math.atan2(-d,f),this._z=Math.atan2(-r,c)):(this._y=0,this._z=Math.atan2(l,a));break;case"ZYX":this._y=Math.asin(-tt(d,-1,1)),Math.abs(d)<.9999999?(this._x=Math.atan2(u,f),this._z=Math.atan2(l,a)):(this._x=0,this._z=Math.atan2(-r,c));break;case"YZX":this._z=Math.asin(tt(l,-1,1)),Math.abs(l)<.9999999?(this._x=Math.atan2(-h,c),this._y=Math.atan2(-d,a)):(this._x=0,this._y=Math.atan2(o,f));break;case"XZY":this._z=Math.asin(-tt(r,-1,1)),Math.abs(r)<.9999999?(this._x=Math.atan2(u,c),this._y=Math.atan2(o,a)):(this._x=Math.atan2(-h,f),this._y=0);break;default:Ne("Euler: .setFromRotationMatrix() encountered an unknown order: "+t)}return this._order=t,n===!0&&this._onChangeCallback(),this}setFromQuaternion(e,t,n){return Cu.makeRotationFromQuaternion(e),this.setFromRotationMatrix(Cu,t,n)}setFromVector3(e,t=this._order){return this.set(e.x,e.y,e.z,t)}reorder(e){return Pu.setFromEuler(this),this.setFromQuaternion(Pu,e)}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._order===this._order}fromArray(e){return this._x=e[0],this._y=e[1],this._z=e[2],e[3]!==void 0&&(this._order=e[3]),this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._order,e}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._order}}hs.DEFAULT_ORDER="XYZ";class bd{constructor(){this.mask=1}set(e){this.mask=(1<<e|0)>>>0}enable(e){this.mask|=1<<e|0}enableAll(){this.mask=-1}toggle(e){this.mask^=1<<e|0}disable(e){this.mask&=~(1<<e|0)}disableAll(){this.mask=0}test(e){return(this.mask&e.mask)!==0}isEnabled(e){return(this.mask&(1<<e|0))!==0}}let cb=0;const Du=new N,Vs=new Zn,Ai=new Xe,jr=new N,ka=new N,hb=new N,db=new Zn,Lu=new N(1,0,0),Iu=new N(0,1,0),Nu=new N(0,0,1),Fu={type:"added"},ub={type:"removed"},Ws={type:"childadded",child:null},jl={type:"childremoved",child:null};class St extends us{constructor(){super(),this.isObject3D=!0,Object.defineProperty(this,"id",{value:cb++}),this.uuid=Mi(),this.name="",this.type="Object3D",this.parent=null,this.children=[],this.up=St.DEFAULT_UP.clone();const e=new N,t=new hs,n=new Zn,s=new N(1,1,1);function a(){n.setFromEuler(t,!1)}function r(){t.setFromQuaternion(n,void 0,!1)}t._onChange(a),n._onChange(r),Object.defineProperties(this,{position:{configurable:!0,enumerable:!0,value:e},rotation:{configurable:!0,enumerable:!0,value:t},quaternion:{configurable:!0,enumerable:!0,value:n},scale:{configurable:!0,enumerable:!0,value:s},modelViewMatrix:{value:new Xe},normalMatrix:{value:new Ye}}),this.matrix=new Xe,this.matrixWorld=new Xe,this.matrixAutoUpdate=St.DEFAULT_MATRIX_AUTO_UPDATE,this.matrixWorldAutoUpdate=St.DEFAULT_MATRIX_WORLD_AUTO_UPDATE,this.matrixWorldNeedsUpdate=!1,this.layers=new bd,this.visible=!0,this.castShadow=!1,this.receiveShadow=!1,this.frustumCulled=!0,this.renderOrder=0,this.animations=[],this.customDepthMaterial=void 0,this.customDistanceMaterial=void 0,this.static=!1,this.userData={},this.pivot=null}onBeforeShadow(){}onAfterShadow(){}onBeforeRender(){}onAfterRender(){}applyMatrix4(e){this.matrixAutoUpdate&&this.updateMatrix(),this.matrix.premultiply(e),this.matrix.decompose(this.position,this.quaternion,this.scale),this.pivot!==null&&this.position.copy(this.pivot).applyMatrix4(this.matrix).sub(this.pivot)}applyQuaternion(e){return this.quaternion.premultiply(e),this}setRotationFromAxisAngle(e,t){this.quaternion.setFromAxisAngle(e,t)}setRotationFromEuler(e){this.quaternion.setFromEuler(e,!0)}setRotationFromMatrix(e){this.quaternion.setFromRotationMatrix(e)}setRotationFromQuaternion(e){this.quaternion.copy(e)}rotateOnAxis(e,t){return Vs.setFromAxisAngle(e,t),this.quaternion.multiply(Vs),this}rotateOnWorldAxis(e,t){return Vs.setFromAxisAngle(e,t),this.quaternion.premultiply(Vs),this}rotateX(e){return this.rotateOnAxis(Lu,e)}rotateY(e){return this.rotateOnAxis(Iu,e)}rotateZ(e){return this.rotateOnAxis(Nu,e)}translateOnAxis(e,t){return Du.copy(e).applyQuaternion(this.quaternion),this.position.add(Du.multiplyScalar(t)),this}translateX(e){return this.translateOnAxis(Lu,e)}translateY(e){return this.translateOnAxis(Iu,e)}translateZ(e){return this.translateOnAxis(Nu,e)}localToWorld(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(this.matrixWorld)}worldToLocal(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(Ai.copy(this.matrixWorld).invert())}lookAt(e,t,n){e.isVector3?jr.copy(e):jr.set(e,t,n);const s=this.parent;this.updateWorldMatrix(!0,!1),ka.setFromMatrixPosition(this.matrixWorld),this.isCamera||this.isLight?Ai.lookAt(ka,jr,this.up):Ai.lookAt(jr,ka,this.up),this.quaternion.setFromRotationMatrix(Ai),s&&(Ai.extractRotation(s.matrixWorld),Vs.setFromRotationMatrix(Ai),this.quaternion.premultiply(Vs.invert()))}add(e){if(arguments.length>1){for(let t=0;t<arguments.length;t++)this.add(arguments[t]);return this}return e===this?(We("Object3D.add: object can't be added as a child of itself.",e),this):(e&&e.isObject3D?(e.removeFromParent(),e.parent=this,this.children.push(e),e.dispatchEvent(Fu),Ws.child=e,this.dispatchEvent(Ws),Ws.child=null):We("Object3D.add: object not an instance of THREE.Object3D.",e),this)}remove(e){if(arguments.length>1){for(let n=0;n<arguments.length;n++)this.remove(arguments[n]);return this}const t=this.children.indexOf(e);return t!==-1&&(e.parent=null,this.children.splice(t,1),e.dispatchEvent(ub),jl.child=e,this.dispatchEvent(jl),jl.child=null),this}removeFromParent(){const e=this.parent;return e!==null&&e.remove(this),this}clear(){return this.remove(...this.children)}attach(e){return this.updateWorldMatrix(!0,!1),Ai.copy(this.matrixWorld).invert(),e.parent!==null&&(e.parent.updateWorldMatrix(!0,!1),Ai.multiply(e.parent.matrixWorld)),e.applyMatrix4(Ai),e.removeFromParent(),e.parent=this,this.children.push(e),e.updateWorldMatrix(!1,!0),e.dispatchEvent(Fu),Ws.child=e,this.dispatchEvent(Ws),Ws.child=null,this}getObjectById(e){return this.getObjectByProperty("id",e)}getObjectByName(e){return this.getObjectByProperty("name",e)}getObjectByProperty(e,t){if(this[e]===t)return this;for(let n=0,s=this.children.length;n<s;n++){const r=this.children[n].getObjectByProperty(e,t);if(r!==void 0)return r}}getObjectsByProperty(e,t,n=[]){this[e]===t&&n.push(this);const s=this.children;for(let a=0,r=s.length;a<r;a++)s[a].getObjectsByProperty(e,t,n);return n}getWorldPosition(e){return this.updateWorldMatrix(!0,!1),e.setFromMatrixPosition(this.matrixWorld)}getWorldQuaternion(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(ka,e,hb),e}getWorldScale(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(ka,db,e),e}getWorldDirection(e){this.updateWorldMatrix(!0,!1);const t=this.matrixWorld.elements;return e.set(t[8],t[9],t[10]).normalize()}raycast(){}intersectsFrustum(){return!0}traverse(e){e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverse(e)}traverseVisible(e){if(this.visible===!1)return;e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverseVisible(e)}traverseAncestors(e){const t=this.parent;t!==null&&(e(t),t.traverseAncestors(e))}updateMatrix(){this.matrix.compose(this.position,this.quaternion,this.scale);const e=this.pivot;if(e!==null){const t=e.x,n=e.y,s=e.z,a=this.matrix.elements;a[12]+=t-a[0]*t-a[4]*n-a[8]*s,a[13]+=n-a[1]*t-a[5]*n-a[9]*s,a[14]+=s-a[2]*t-a[6]*n-a[10]*s}this.matrixWorldNeedsUpdate=!0}updateMatrixWorld(e){this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||e)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,e=!0);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].updateMatrixWorld(e)}updateWorldMatrix(e,t,n=!1){const s=this.parent;if(e===!0&&s!==null&&s.updateWorldMatrix(!0,!1),this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||n)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,n=!0),t===!0){const a=this.children;for(let r=0,o=a.length;r<o;r++)a[r].updateWorldMatrix(!1,!0,n)}}toJSON(e){const t=e===void 0||typeof e=="string",n={};t&&(e={geometries:{},materials:{},textures:{},images:{},shapes:{},skeletons:{},animations:{},nodes:{}},n.metadata={version:4.7,type:"Object",generator:"Object3D.toJSON"});const s={};s.uuid=this.uuid,s.type=this.type,s.name=this.name,s.castShadow=this.castShadow,s.receiveShadow=this.receiveShadow,s.visible=this.visible,s.frustumCulled=this.frustumCulled,s.renderOrder=this.renderOrder,s.static=this.static,s.matrixAutoUpdate=this.matrixAutoUpdate,Object.keys(this.userData).length>0&&(s.userData=this.userData),s.layers=this.layers.mask,s.matrix=this.matrix.toArray(),s.up=this.up.toArray(),this.pivot!==null&&(s.pivot=this.pivot.toArray()),this.morphTargetDictionary!==void 0&&(s.morphTargetDictionary=Object.assign({},this.morphTargetDictionary)),this.morphTargetInfluences!==void 0&&(s.morphTargetInfluences=this.morphTargetInfluences.slice()),this.isInstancedMesh&&(s.type="InstancedMesh",s.count=this.count,s.instanceMatrix=this.instanceMatrix.toJSON(),this.instanceColor!==null&&(s.instanceColor=this.instanceColor.toJSON())),this.isBatchedMesh&&(s.type="BatchedMesh",s.perObjectFrustumCulled=this.perObjectFrustumCulled,s.sortObjects=this.sortObjects,s.drawRanges=this._drawRanges,s.reservedRanges=this._reservedRanges,s.geometryInfo=this._geometryInfo.map(o=>({...o,boundingBox:o.boundingBox?o.boundingBox.toJSON():void 0,boundingSphere:o.boundingSphere?o.boundingSphere.toJSON():void 0})),s.instanceInfo=this._instanceInfo.map(o=>({...o})),s.availableInstanceIds=this._availableInstanceIds.slice(),s.availableGeometryIds=this._availableGeometryIds.slice(),s.nextIndexStart=this._nextIndexStart,s.nextVertexStart=this._nextVertexStart,s.geometryCount=this._geometryCount,s.maxInstanceCount=this._maxInstanceCount,s.maxVertexCount=this._maxVertexCount,s.maxIndexCount=this._maxIndexCount,s.geometryInitialized=this._geometryInitialized,s.matricesTexture=this._matricesTexture.toJSON(e),s.indirectTexture=this._indirectTexture.toJSON(e),this._colorsTexture!==null&&(s.colorsTexture=this._colorsTexture.toJSON(e)),this.boundingSphere!==null&&(s.boundingSphere=this.boundingSphere.toJSON()),this.boundingBox!==null&&(s.boundingBox=this.boundingBox.toJSON()));function a(o,l){return o[l.uuid]===void 0&&(o[l.uuid]=l.toJSON(e)),l.uuid}if(this.isScene)this.background&&(this.background.isColor?s.background=this.background.toJSON():this.background.isTexture&&(s.background=this.background.toJSON(e).uuid)),this.environment&&this.environment.isTexture&&this.environment.isRenderTargetTexture!==!0&&(s.environment=this.environment.toJSON(e).uuid);else if(this.isMesh||this.isLine||this.isPoints){s.geometry=a(e.geometries,this.geometry);const o=this.geometry.parameters;if(o!==void 0&&o.shapes!==void 0){const l=o.shapes;if(Array.isArray(l))for(let c=0,h=l.length;c<h;c++){const d=l[c];a(e.shapes,d)}else a(e.shapes,l)}}if(this.isSkinnedMesh&&(s.bindMode=this.bindMode,s.bindMatrix=this.bindMatrix.toArray(),this.skeleton!==void 0&&(a(e.skeletons,this.skeleton),s.skeleton=this.skeleton.uuid)),this.material!==void 0)if(Array.isArray(this.material)){const o=[];for(let l=0,c=this.material.length;l<c;l++)o.push(a(e.materials,this.material[l]));s.material=o}else s.material=a(e.materials,this.material);if(this.children.length>0){s.children=[];for(let o=0;o<this.children.length;o++)s.children.push(this.children[o].toJSON(e).object)}if(this.animations.length>0){s.animations=[];for(let o=0;o<this.animations.length;o++){const l=this.animations[o];s.animations.push(a(e.animations,l))}}if(t){const o=r(e.geometries),l=r(e.materials),c=r(e.textures),h=r(e.images),d=r(e.shapes),u=r(e.skeletons),f=r(e.animations),g=r(e.nodes);o.length>0&&(n.geometries=o),l.length>0&&(n.materials=l),c.length>0&&(n.textures=c),h.length>0&&(n.images=h),d.length>0&&(n.shapes=d),u.length>0&&(n.skeletons=u),f.length>0&&(n.animations=f),g.length>0&&(n.nodes=g)}return n.object=s,n;function r(o){const l=[];for(const c in o){const h=o[c];delete h.metadata,l.push(h)}return l}}clone(e){return new this.constructor().copy(this,e)}copy(e,t=!0){if(this.name=e.name,this.up.copy(e.up),this.position.copy(e.position),this.rotation.order=e.rotation.order,this.quaternion.copy(e.quaternion),this.scale.copy(e.scale),this.pivot=e.pivot!==null?e.pivot.clone():null,this.matrix.copy(e.matrix),this.matrixWorld.copy(e.matrixWorld),this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrixWorldAutoUpdate=e.matrixWorldAutoUpdate,this.matrixWorldNeedsUpdate=e.matrixWorldNeedsUpdate,this.layers.mask=e.layers.mask,this.visible=e.visible,this.castShadow=e.castShadow,this.receiveShadow=e.receiveShadow,this.frustumCulled=e.frustumCulled,this.renderOrder=e.renderOrder,this.static=e.static,this.animations=e.animations.slice(),this.userData=JSON.parse(JSON.stringify(e.userData)),t===!0)for(let n=0;n<e.children.length;n++){const s=e.children[n];this.add(s.clone())}return this}dispose(){this.dispatchEvent({type:"dispose"})}}St.DEFAULT_UP=new N(0,1,0);St.DEFAULT_MATRIX_AUTO_UPDATE=!0;St.DEFAULT_MATRIX_WORLD_AUTO_UPDATE=!0;class jn extends St{constructor(){super(),this.isGroup=!0,this.type="Group"}}const fb={type:"move"};class Kl{constructor(){this._targetRay=null,this._grip=null,this._hand=null}getHandSpace(){return this._hand===null&&(this._hand=new jn,this._hand.matrixAutoUpdate=!1,this._hand.visible=!1,this._hand.joints={},this._hand.inputState={pinching:!1}),this._hand}getTargetRaySpace(){return this._targetRay===null&&(this._targetRay=new jn,this._targetRay.matrixAutoUpdate=!1,this._targetRay.visible=!1,this._targetRay.hasLinearVelocity=!1,this._targetRay.linearVelocity=new N,this._targetRay.hasAngularVelocity=!1,this._targetRay.angularVelocity=new N),this._targetRay}getGripSpace(){return this._grip===null&&(this._grip=new jn,this._grip.matrixAutoUpdate=!1,this._grip.visible=!1,this._grip.hasLinearVelocity=!1,this._grip.linearVelocity=new N,this._grip.hasAngularVelocity=!1,this._grip.angularVelocity=new N,this._grip.eventsEnabled=!1),this._grip}dispatchEvent(e){return this._targetRay!==null&&this._targetRay.dispatchEvent(e),this._grip!==null&&this._grip.dispatchEvent(e),this._hand!==null&&this._hand.dispatchEvent(e),this}connect(e){if(e&&e.hand){const t=this._hand;if(t)for(const n of e.hand.values())this._getHandJoint(t,n)}return this.dispatchEvent({type:"connected",data:e}),this}disconnect(e){return this.dispatchEvent({type:"disconnected",data:e}),this._targetRay!==null&&(this._targetRay.visible=!1),this._grip!==null&&(this._grip.visible=!1),this._hand!==null&&(this._hand.visible=!1),this}update(e,t,n){let s=null,a=null,r=null;const o=this._targetRay,l=this._grip,c=this._hand;if(e&&t.session.visibilityState!=="visible-blurred"){if(c&&e.hand){r=!0;for(const b of e.hand.values()){const m=t.getJointPose(b,n),p=this._getHandJoint(c,b);m!==null&&(p.matrix.fromArray(m.transform.matrix),p.matrix.decompose(p.position,p.quaternion,p.scale),p.matrixWorldNeedsUpdate=!0,p.jointRadius=m.radius),p.visible=m!==null}const h=c.joints["index-finger-tip"],d=c.joints["thumb-tip"],u=h.position.distanceTo(d.position),f=.02,g=.005;c.inputState.pinching&&u>f+g?(c.inputState.pinching=!1,this.dispatchEvent({type:"pinchend",handedness:e.handedness,target:this})):!c.inputState.pinching&&u<=f-g&&(c.inputState.pinching=!0,this.dispatchEvent({type:"pinchstart",handedness:e.handedness,target:this}))}else l!==null&&e.gripSpace&&(a=t.getPose(e.gripSpace,n),a!==null&&(l.matrix.fromArray(a.transform.matrix),l.matrix.decompose(l.position,l.quaternion,l.scale),l.matrixWorldNeedsUpdate=!0,a.linearVelocity?(l.hasLinearVelocity=!0,l.linearVelocity.copy(a.linearVelocity)):l.hasLinearVelocity=!1,a.angularVelocity?(l.hasAngularVelocity=!0,l.angularVelocity.copy(a.angularVelocity)):l.hasAngularVelocity=!1,l.eventsEnabled&&l.dispatchEvent({type:"gripUpdated",data:e,target:this})));o!==null&&(s=t.getPose(e.targetRaySpace,n),s===null&&a!==null&&(s=a),s!==null&&(o.matrix.fromArray(s.transform.matrix),o.matrix.decompose(o.position,o.quaternion,o.scale),o.matrixWorldNeedsUpdate=!0,s.linearVelocity?(o.hasLinearVelocity=!0,o.linearVelocity.copy(s.linearVelocity)):o.hasLinearVelocity=!1,s.angularVelocity?(o.hasAngularVelocity=!0,o.angularVelocity.copy(s.angularVelocity)):o.hasAngularVelocity=!1,this.dispatchEvent(fb)))}return o!==null&&(o.visible=s!==null),l!==null&&(l.visible=a!==null),c!==null&&(c.visible=r!==null),this}_getHandJoint(e,t){if(e.joints[t.jointName]===void 0){const n=new jn;n.matrixAutoUpdate=!1,n.visible=!1,e.joints[t.jointName]=n,e.add(n)}return e.joints[t.jointName]}}const fm={aliceblue:15792383,antiquewhite:16444375,aqua:65535,aquamarine:8388564,azure:15794175,beige:16119260,bisque:16770244,black:0,blanchedalmond:16772045,blue:255,blueviolet:9055202,brown:10824234,burlywood:14596231,cadetblue:6266528,chartreuse:8388352,chocolate:13789470,coral:16744272,cornflowerblue:6591981,cornsilk:16775388,crimson:14423100,cyan:65535,darkblue:139,darkcyan:35723,darkgoldenrod:12092939,darkgray:11119017,darkgreen:25600,darkgrey:11119017,darkkhaki:12433259,darkmagenta:9109643,darkolivegreen:5597999,darkorange:16747520,darkorchid:10040012,darkred:9109504,darksalmon:15308410,darkseagreen:9419919,darkslateblue:4734347,darkslategray:3100495,darkslategrey:3100495,darkturquoise:52945,darkviolet:9699539,deeppink:16716947,deepskyblue:49151,dimgray:6908265,dimgrey:6908265,dodgerblue:2003199,firebrick:11674146,floralwhite:16775920,forestgreen:2263842,fuchsia:16711935,gainsboro:14474460,ghostwhite:16316671,gold:16766720,goldenrod:14329120,gray:8421504,green:32768,greenyellow:11403055,grey:8421504,honeydew:15794160,hotpink:16738740,indianred:13458524,indigo:4915330,ivory:16777200,khaki:15787660,lavender:15132410,lavenderblush:16773365,lawngreen:8190976,lemonchiffon:16775885,lightblue:11393254,lightcoral:15761536,lightcyan:14745599,lightgoldenrodyellow:16448210,lightgray:13882323,lightgreen:9498256,lightgrey:13882323,lightpink:16758465,lightsalmon:16752762,lightseagreen:2142890,lightskyblue:8900346,lightslategray:7833753,lightslategrey:7833753,lightsteelblue:11584734,lightyellow:16777184,lime:65280,limegreen:3329330,linen:16445670,magenta:16711935,maroon:8388608,mediumaquamarine:6737322,mediumblue:205,mediumorchid:12211667,mediumpurple:9662683,mediumseagreen:3978097,mediumslateblue:8087790,mediumspringgreen:64154,mediumturquoise:4772300,mediumvioletred:13047173,midnightblue:1644912,mintcream:16121850,mistyrose:16770273,moccasin:16770229,navajowhite:16768685,navy:128,oldlace:16643558,olive:8421376,olivedrab:7048739,orange:16753920,orangered:16729344,orchid:14315734,palegoldenrod:15657130,palegreen:10025880,paleturquoise:11529966,palevioletred:14381203,papayawhip:16773077,peachpuff:16767673,peru:13468991,pink:16761035,plum:14524637,powderblue:11591910,purple:8388736,rebeccapurple:6697881,red:16711680,rosybrown:12357519,royalblue:4286945,saddlebrown:9127187,salmon:16416882,sandybrown:16032864,seagreen:3050327,seashell:16774638,sienna:10506797,silver:12632256,skyblue:8900331,slateblue:6970061,slategray:7372944,slategrey:7372944,snow:16775930,springgreen:65407,steelblue:4620980,tan:13808780,teal:32896,thistle:14204888,tomato:16737095,turquoise:4251856,violet:15631086,wheat:16113331,white:16777215,whitesmoke:16119285,yellow:16776960,yellowgreen:10145074},Yi={h:0,s:0,l:0},Kr={h:0,s:0,l:0};function $l(i,e,t){return t<0&&(t+=1),t>1&&(t-=1),t<1/6?i+(e-i)*6*t:t<1/2?e:t<2/3?i+(e-i)*6*(2/3-t):i}class Ie{constructor(e,t,n){return this.isColor=!0,this.r=1,this.g=1,this.b=1,this.set(e,t,n)}set(e,t,n){if(t===void 0&&n===void 0){const s=e;s&&s.isColor?this.copy(s):typeof s=="number"?this.setHex(s):typeof s=="string"&&this.setStyle(s)}else this.setRGB(e,t,n);return this}setScalar(e){return this.r=e,this.g=e,this.b=e,this}setHex(e,t=Lt){return e=Math.floor(e),this.r=(e>>16&255)/255,this.g=(e>>8&255)/255,this.b=(e&255)/255,st.colorSpaceToWorking(this,t),this}setRGB(e,t,n,s=st.workingColorSpace){return this.r=e,this.g=t,this.b=n,st.colorSpaceToWorking(this,s),this}setHSL(e,t,n,s=st.workingColorSpace){if(e=fd(e,1),t=tt(t,0,1),n=tt(n,0,1),t===0)this.r=this.g=this.b=n;else{const a=n<=.5?n*(1+t):n+t-n*t,r=2*n-a;this.r=$l(r,a,e+1/3),this.g=$l(r,a,e),this.b=$l(r,a,e-1/3)}return st.colorSpaceToWorking(this,s),this}setStyle(e,t=Lt){function n(a){a!==void 0&&parseFloat(a)<1&&Ne("Color: Alpha component of "+e+" will be ignored.")}let s;if(s=/^(\w+)\(([^\)]*)\)/.exec(e)){let a;const r=s[1],o=s[2];switch(r){case"rgb":case"rgba":if(a=/^\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setRGB(Math.min(255,parseInt(a[1],10))/255,Math.min(255,parseInt(a[2],10))/255,Math.min(255,parseInt(a[3],10))/255,t);if(a=/^\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setRGB(Math.min(100,parseFloat(a[1]))/100,Math.min(100,parseFloat(a[2]))/100,Math.min(100,parseFloat(a[3]))/100,t);break;case"hsl":case"hsla":if(a=/^\s*([+-]?(?:\d+(?:\.\d+)?|\.\d+))\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setHSL(parseFloat(a[1])/360,parseFloat(a[2])/100,parseFloat(a[3])/100,t);break;default:Ne("Color: Unknown color model "+e)}}else if(s=/^\#([A-Fa-f\d]+)$/.exec(e)){const a=s[1],r=a.length;if(r===3)return this.setRGB(parseInt(a.charAt(0),16)/15,parseInt(a.charAt(1),16)/15,parseInt(a.charAt(2),16)/15,t);if(r===6)return this.setHex(parseInt(a,16),t);Ne("Color: Invalid hex color "+e)}else if(e&&e.length>0)return this.setColorName(e,t);return this}setColorName(e,t=Lt){const n=fm[e.toLowerCase()];return n!==void 0?this.setHex(n,t):Ne("Color: Unknown color "+e),this}clone(){return new this.constructor(this.r,this.g,this.b)}copy(e){return this.r=e.r,this.g=e.g,this.b=e.b,this}copySRGBToLinear(e){return this.r=Xi(e.r),this.g=Xi(e.g),this.b=Xi(e.b),this}copyLinearToSRGB(e){return this.r=ga(e.r),this.g=ga(e.g),this.b=ga(e.b),this}convertSRGBToLinear(){return this.copySRGBToLinear(this),this}convertLinearToSRGB(){return this.copyLinearToSRGB(this),this}getHex(e=Lt){return st.workingToColorSpace(dn.copy(this),e),Math.round(tt(dn.r*255,0,255))*65536+Math.round(tt(dn.g*255,0,255))*256+Math.round(tt(dn.b*255,0,255))}getHexString(e=Lt){return("000000"+this.getHex(e).toString(16)).slice(-6)}getHSL(e,t=st.workingColorSpace){st.workingToColorSpace(dn.copy(this),t);const n=dn.r,s=dn.g,a=dn.b,r=Math.max(n,s,a),o=Math.min(n,s,a);let l,c;const h=(o+r)/2;if(o===r)l=0,c=0;else{const d=r-o;switch(c=h<=.5?d/(r+o):d/(2-r-o),r){case n:l=(s-a)/d+(s<a?6:0);break;case s:l=(a-n)/d+2;break;case a:l=(n-s)/d+4;break}l/=6}return e.h=l,e.s=c,e.l=h,e}getRGB(e,t=st.workingColorSpace){return st.workingToColorSpace(dn.copy(this),t),e.r=dn.r,e.g=dn.g,e.b=dn.b,e}getStyle(e=Lt){st.workingToColorSpace(dn.copy(this),e);const t=dn.r,n=dn.g,s=dn.b;return e!==Lt?`color(${e} ${t.toFixed(3)} ${n.toFixed(3)} ${s.toFixed(3)})`:`rgb(${Math.round(t*255)},${Math.round(n*255)},${Math.round(s*255)})`}offsetHSL(e,t,n){return this.getHSL(Yi),this.setHSL(Yi.h+e,Yi.s+t,Yi.l+n)}add(e){return this.r+=e.r,this.g+=e.g,this.b+=e.b,this}addColors(e,t){return this.r=e.r+t.r,this.g=e.g+t.g,this.b=e.b+t.b,this}addScalar(e){return this.r+=e,this.g+=e,this.b+=e,this}sub(e){return this.r=Math.max(0,this.r-e.r),this.g=Math.max(0,this.g-e.g),this.b=Math.max(0,this.b-e.b),this}multiply(e){return this.r*=e.r,this.g*=e.g,this.b*=e.b,this}multiplyScalar(e){return this.r*=e,this.g*=e,this.b*=e,this}lerp(e,t){return this.r+=(e.r-this.r)*t,this.g+=(e.g-this.g)*t,this.b+=(e.b-this.b)*t,this}lerpColors(e,t,n){return this.r=e.r+(t.r-e.r)*n,this.g=e.g+(t.g-e.g)*n,this.b=e.b+(t.b-e.b)*n,this}lerpHSL(e,t){this.getHSL(Yi),e.getHSL(Kr);const n=mr(Yi.h,Kr.h,t),s=mr(Yi.s,Kr.s,t),a=mr(Yi.l,Kr.l,t);return this.setHSL(n,s,a),this}setFromVector3(e){return this.r=e.x,this.g=e.y,this.b=e.z,this}applyMatrix3(e){const t=this.r,n=this.g,s=this.b,a=e.elements;return this.r=a[0]*t+a[3]*n+a[6]*s,this.g=a[1]*t+a[4]*n+a[7]*s,this.b=a[2]*t+a[5]*n+a[8]*s,this}equals(e){return e.r===this.r&&e.g===this.g&&e.b===this.b}fromArray(e,t=0){return this.r=e[t],this.g=e[t+1],this.b=e[t+2],this}toArray(e=[],t=0){return e[t]=this.r,e[t+1]=this.g,e[t+2]=this.b,e}fromBufferAttribute(e,t){return this.r=e.getX(t),this.g=e.getY(t),this.b=e.getZ(t),this}toJSON(){return this.getHex()}*[Symbol.iterator](){yield this.r,yield this.g,yield this.b}}const dn=new Ie;Ie.NAMES=fm;class _d{constructor(e,t=25e-5){this.isFogExp2=!0,this.name="",this.color=new Ie(e),this.density=t}clone(){return new _d(this.color,this.density)}toJSON(){return{type:"FogExp2",name:this.name,color:this.color.getHex(),density:this.density}}}class vd{constructor(e,t=1,n=1e3){this.isFog=!0,this.name="",this.color=new Ie(e),this.near=t,this.far=n}clone(){return new vd(this.color,this.near,this.far)}toJSON(){return{type:"Fog",name:this.name,color:this.color.getHex(),near:this.near,far:this.far}}}class pb extends St{constructor(){super(),this.isScene=!0,this.type="Scene",this.background=null,this.environment=null,this.fog=null,this.backgroundBlurriness=0,this.backgroundIntensity=1,this.backgroundRotation=new hs,this.environmentIntensity=1,this.environmentRotation=new hs,this.overrideMaterial=null,typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}copy(e,t){return super.copy(e,t),this.background=e.background!==null?e.background.clone():null,this.environment=e.environment!==null?e.environment.clone():null,this.fog=e.fog!==null?e.fog.clone():null,this.backgroundBlurriness=e.backgroundBlurriness,this.backgroundIntensity=e.backgroundIntensity,this.backgroundRotation.copy(e.backgroundRotation),this.environmentIntensity=e.environmentIntensity,this.environmentRotation.copy(e.environmentRotation),this.overrideMaterial=e.overrideMaterial!==null?e.overrideMaterial.clone():null,this.matrixAutoUpdate=e.matrixAutoUpdate,this}toJSON(e){const t=super.toJSON(e);return this.fog!==null&&(t.object.fog=this.fog.toJSON()),t.object.backgroundBlurriness=this.backgroundBlurriness,t.object.backgroundIntensity=this.backgroundIntensity,t.object.backgroundRotation=this.backgroundRotation.toArray(),t.object.environmentIntensity=this.environmentIntensity,t.object.environmentRotation=this.environmentRotation.toArray(),t}}const ti=new N,Ri=new N,Yl=new N,Ci=new N,qs=new N,Xs=new N,Uu=new N,Jl=new N,Zl=new N,Ql=new N,ec=new Tt,tc=new Tt,nc=new Tt;class Vn{constructor(e=new N,t=new N,n=new N){this.a=e,this.b=t,this.c=n}static getNormal(e,t,n,s){s.subVectors(n,t),ti.subVectors(e,t),s.cross(ti);const a=s.lengthSq();return a>0?s.multiplyScalar(1/Math.sqrt(a)):s.set(0,0,0)}static getBarycoord(e,t,n,s,a){ti.subVectors(s,t),Ri.subVectors(n,t),Yl.subVectors(e,t);const r=ti.dot(ti),o=ti.dot(Ri),l=ti.dot(Yl),c=Ri.dot(Ri),h=Ri.dot(Yl),d=r*c-o*o;if(d===0)return a.set(0,0,0),null;const u=1/d,f=(c*l-o*h)*u,g=(r*h-o*l)*u;return a.set(1-f-g,g,f)}static containsPoint(e,t,n,s){return this.getBarycoord(e,t,n,s,Ci)===null?!1:Ci.x>=0&&Ci.y>=0&&Ci.x+Ci.y<=1}static getInterpolation(e,t,n,s,a,r,o,l){return this.getBarycoord(e,t,n,s,Ci)===null?(l.x=0,l.y=0,"z"in l&&(l.z=0),"w"in l&&(l.w=0),null):(l.setScalar(0),l.addScaledVector(a,Ci.x),l.addScaledVector(r,Ci.y),l.addScaledVector(o,Ci.z),l)}static getInterpolatedAttribute(e,t,n,s,a,r){return ec.setScalar(0),tc.setScalar(0),nc.setScalar(0),ec.fromBufferAttribute(e,t),tc.fromBufferAttribute(e,n),nc.fromBufferAttribute(e,s),r.setScalar(0),r.addScaledVector(ec,a.x),r.addScaledVector(tc,a.y),r.addScaledVector(nc,a.z),r}static isFrontFacing(e,t,n,s){return ti.subVectors(n,t),Ri.subVectors(e,t),ti.cross(Ri).dot(s)<0}set(e,t,n){return this.a.copy(e),this.b.copy(t),this.c.copy(n),this}setFromPointsAndIndices(e,t,n,s){return this.a.copy(e[t]),this.b.copy(e[n]),this.c.copy(e[s]),this}setFromAttributeAndIndices(e,t,n,s){return this.a.fromBufferAttribute(e,t),this.b.fromBufferAttribute(e,n),this.c.fromBufferAttribute(e,s),this}clone(){return new this.constructor().copy(this)}copy(e){return this.a.copy(e.a),this.b.copy(e.b),this.c.copy(e.c),this}getArea(){return ti.subVectors(this.c,this.b),Ri.subVectors(this.a,this.b),ti.cross(Ri).length()*.5}getMidpoint(e){return e.addVectors(this.a,this.b).add(this.c).multiplyScalar(1/3)}getNormal(e){return Vn.getNormal(this.a,this.b,this.c,e)}getPlane(e){return e.setFromCoplanarPoints(this.a,this.b,this.c)}getBarycoord(e,t){return Vn.getBarycoord(e,this.a,this.b,this.c,t)}getInterpolation(e,t,n,s,a){return Vn.getInterpolation(e,this.a,this.b,this.c,t,n,s,a)}containsPoint(e){return Vn.containsPoint(e,this.a,this.b,this.c)}isFrontFacing(e){return Vn.isFrontFacing(this.a,this.b,this.c,e)}intersectsBox(e){return e.intersectsTriangle(this)}closestPointToPoint(e,t){const n=this.a,s=this.b,a=this.c;let r,o;qs.subVectors(s,n),Xs.subVectors(a,n),Jl.subVectors(e,n);const l=qs.dot(Jl),c=Xs.dot(Jl);if(l<=0&&c<=0)return t.copy(n);Zl.subVectors(e,s);const h=qs.dot(Zl),d=Xs.dot(Zl);if(h>=0&&d<=h)return t.copy(s);const u=l*d-h*c;if(u<=0&&l>=0&&h<=0&&l-h>0)return r=l/(l-h),t.copy(n).addScaledVector(qs,r);Ql.subVectors(e,a);const f=qs.dot(Ql),g=Xs.dot(Ql);if(g>=0&&f<=g)return t.copy(a);const b=f*c-l*g;if(b<=0&&c>=0&&g<=0)return o=c/(c-g),t.copy(n).addScaledVector(Xs,o);const m=h*g-f*d;if(m<=0&&d-h>=0&&f-g>=0)return Uu.subVectors(a,s),o=(d-h)/(d-h+(f-g)),t.copy(s).addScaledVector(Uu,o);const p=1/(m+b+u);return r=b*p,o=u*p,t.copy(n).addScaledVector(qs,r).addScaledVector(Xs,o)}equals(e){return e.a.equals(this.a)&&e.b.equals(this.b)&&e.c.equals(this.c)}}class kn{constructor(e=new N(1/0,1/0,1/0),t=new N(-1/0,-1/0,-1/0)){this.isBox3=!0,this.min=e,this.max=t}set(e,t){return this.min.copy(e),this.max.copy(t),this}setFromArray(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t+=3)this.expandByPoint(ni.fromArray(e,t));return this}setFromBufferAttribute(e){this.makeEmpty();for(let t=0,n=e.count;t<n;t++)this.expandByPoint(ni.fromBufferAttribute(e,t));return this}setFromPoints(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t++)this.expandByPoint(e[t]);return this}setFromCenterAndSize(e,t){const n=ni.copy(t).multiplyScalar(.5);return this.min.copy(e).sub(n),this.max.copy(e).add(n),this}setFromObject(e,t=!1){return this.makeEmpty(),this.expandByObject(e,t)}clone(){return new this.constructor().copy(this)}copy(e){return this.min.copy(e.min),this.max.copy(e.max),this}makeEmpty(){return this.min.x=this.min.y=this.min.z=1/0,this.max.x=this.max.y=this.max.z=-1/0,this}isEmpty(){return this.max.x<this.min.x||this.max.y<this.min.y||this.max.z<this.min.z}getCenter(e){return this.isEmpty()?e.set(0,0,0):e.addVectors(this.min,this.max).multiplyScalar(.5)}getSize(e){return this.isEmpty()?e.set(0,0,0):e.subVectors(this.max,this.min)}expandByPoint(e){return this.min.min(e),this.max.max(e),this}expandByVector(e){return this.min.sub(e),this.max.add(e),this}expandByScalar(e){return this.min.addScalar(-e),this.max.addScalar(e),this}expandByObject(e,t=!1){e.updateWorldMatrix(!1,!1);const n=e.geometry;if(n!==void 0){const a=n.getAttribute("position");if(t===!0&&a!==void 0&&e.isInstancedMesh!==!0&&e.isBatchedMesh!==!0)for(let r=0,o=a.count;r<o;r++)e.isMesh===!0?e.getVertexPosition(r,ni):ni.fromBufferAttribute(a,r),ni.applyMatrix4(e.matrixWorld),this.expandByPoint(ni);else e.boundingBox!==void 0?(e.boundingBox===null&&e.computeBoundingBox(),$r.copy(e.boundingBox)):(n.boundingBox===null&&n.computeBoundingBox(),$r.copy(n.boundingBox)),$r.applyMatrix4(e.matrixWorld),this.union($r)}const s=e.children;for(let a=0,r=s.length;a<r;a++)this.expandByObject(s[a],t);return this}containsPoint(e){return e.x>=this.min.x&&e.x<=this.max.x&&e.y>=this.min.y&&e.y<=this.max.y&&e.z>=this.min.z&&e.z<=this.max.z}containsBox(e){return this.min.x<=e.min.x&&e.max.x<=this.max.x&&this.min.y<=e.min.y&&e.max.y<=this.max.y&&this.min.z<=e.min.z&&e.max.z<=this.max.z}getParameter(e,t){return t.set((e.x-this.min.x)/(this.max.x-this.min.x),(e.y-this.min.y)/(this.max.y-this.min.y),(e.z-this.min.z)/(this.max.z-this.min.z))}intersectsBox(e){return e.max.x>=this.min.x&&e.min.x<=this.max.x&&e.max.y>=this.min.y&&e.min.y<=this.max.y&&e.max.z>=this.min.z&&e.min.z<=this.max.z}intersectsSphere(e){return this.clampPoint(e.center,ni),ni.distanceToSquared(e.center)<=e.radius*e.radius}intersectsPlane(e){let t,n;return e.normal.x>0?(t=e.normal.x*this.min.x,n=e.normal.x*this.max.x):(t=e.normal.x*this.max.x,n=e.normal.x*this.min.x),e.normal.y>0?(t+=e.normal.y*this.min.y,n+=e.normal.y*this.max.y):(t+=e.normal.y*this.max.y,n+=e.normal.y*this.min.y),e.normal.z>0?(t+=e.normal.z*this.min.z,n+=e.normal.z*this.max.z):(t+=e.normal.z*this.max.z,n+=e.normal.z*this.min.z),t<=-e.constant&&n>=-e.constant}intersectsTriangle(e){if(this.isEmpty())return!1;this.getCenter(Ba),Yr.subVectors(this.max,Ba),js.subVectors(e.a,Ba),Ks.subVectors(e.b,Ba),$s.subVectors(e.c,Ba),Ji.subVectors(Ks,js),Zi.subVectors($s,Ks),bs.subVectors(js,$s);let t=[0,-Ji.z,Ji.y,0,-Zi.z,Zi.y,0,-bs.z,bs.y,Ji.z,0,-Ji.x,Zi.z,0,-Zi.x,bs.z,0,-bs.x,-Ji.y,Ji.x,0,-Zi.y,Zi.x,0,-bs.y,bs.x,0];return!ic(t,js,Ks,$s,Yr)||(t=[1,0,0,0,1,0,0,0,1],!ic(t,js,Ks,$s,Yr))?!1:(Jr.crossVectors(Ji,Zi),t=[Jr.x,Jr.y,Jr.z],ic(t,js,Ks,$s,Yr))}clampPoint(e,t){return t.copy(e).clamp(this.min,this.max)}distanceToPoint(e){return this.clampPoint(e,ni).distanceTo(e)}getBoundingSphere(e){return this.isEmpty()?e.makeEmpty():(this.getCenter(e.center),e.radius=this.getSize(ni).length()*.5),e}intersect(e){return this.min.max(e.min),this.max.min(e.max),this.isEmpty()&&this.makeEmpty(),this}union(e){return this.min.min(e.min),this.max.max(e.max),this}applyMatrix4(e){return this.isEmpty()?this:(Pi[0].set(this.min.x,this.min.y,this.min.z).applyMatrix4(e),Pi[1].set(this.min.x,this.min.y,this.max.z).applyMatrix4(e),Pi[2].set(this.min.x,this.max.y,this.min.z).applyMatrix4(e),Pi[3].set(this.min.x,this.max.y,this.max.z).applyMatrix4(e),Pi[4].set(this.max.x,this.min.y,this.min.z).applyMatrix4(e),Pi[5].set(this.max.x,this.min.y,this.max.z).applyMatrix4(e),Pi[6].set(this.max.x,this.max.y,this.min.z).applyMatrix4(e),Pi[7].set(this.max.x,this.max.y,this.max.z).applyMatrix4(e),this.setFromPoints(Pi),this)}translate(e){return this.min.add(e),this.max.add(e),this}equals(e){return e.min.equals(this.min)&&e.max.equals(this.max)}toJSON(){return{min:this.min.toArray(),max:this.max.toArray()}}fromJSON(e){return this.min.fromArray(e.min),this.max.fromArray(e.max),this}}const Pi=[new N,new N,new N,new N,new N,new N,new N,new N],ni=new N,$r=new kn,js=new N,Ks=new N,$s=new N,Ji=new N,Zi=new N,bs=new N,Ba=new N,Yr=new N,Jr=new N,_s=new N;function ic(i,e,t,n,s){for(let a=0,r=i.length-3;a<=r;a+=3){_s.fromArray(i,a);const o=s.x*Math.abs(_s.x)+s.y*Math.abs(_s.y)+s.z*Math.abs(_s.z),l=e.dot(_s),c=t.dot(_s),h=n.dot(_s);if(Math.max(-Math.max(l,c,h),Math.min(l,c,h))>o)return!1}return!0}const zi=mb();function mb(){const i=new ArrayBuffer(4),e=new Float32Array(i),t=new Uint32Array(i),n=new Uint32Array(512),s=new Uint32Array(512);for(let l=0;l<256;++l){const c=l-127;c<-27?(n[l]=0,n[l|256]=32768,s[l]=24,s[l|256]=24):c<-14?(n[l]=1024>>-c-14,n[l|256]=1024>>-c-14|32768,s[l]=-c-1,s[l|256]=-c-1):c<=15?(n[l]=c+15<<10,n[l|256]=c+15<<10|32768,s[l]=13,s[l|256]=13):c<128?(n[l]=31744,n[l|256]=64512,s[l]=24,s[l|256]=24):(n[l]=31744,n[l|256]=64512,s[l]=13,s[l|256]=13)}const a=new Uint32Array(2048),r=new Uint32Array(64),o=new Uint32Array(64);for(let l=1;l<1024;++l){let c=l<<13,h=0;for(;(c&8388608)===0;)c<<=1,h-=8388608;c&=-8388609,h+=947912704,a[l]=c|h}for(let l=1024;l<2048;++l)a[l]=939524096+(l-1024<<13);for(let l=1;l<31;++l)r[l]=l<<23;r[31]=1199570944,r[32]=2147483648;for(let l=33;l<63;++l)r[l]=2147483648+(l-32<<23);r[63]=3347054592;for(let l=1;l<64;++l)l!==32&&(o[l]=1024);return{floatView:e,uint32View:t,baseTable:n,shiftTable:s,mantissaTable:a,exponentTable:r,offsetTable:o}}function gb(i){Math.abs(i)>65504&&Ne("DataUtils.toHalfFloat(): Value out of range."),i=tt(i,-65504,65504),zi.floatView[0]=i;const e=zi.uint32View[0],t=e>>23&511;return zi.baseTable[t]+((e&8388607)>>zi.shiftTable[t])}function bb(i){const e=i>>10;return zi.uint32View[0]=zi.mantissaTable[zi.offsetTable[e]+(i&1023)]+zi.exponentTable[e],zi.floatView[0]}class Zr{static toHalfFloat(e){return gb(e)}static fromHalfFloat(e){return bb(e)}}const Ot=new N,Qr=new Ee;let _b=0;class Tn extends us{constructor(e,t,n=!1){if(super(),Array.isArray(e))throw new TypeError("THREE.BufferAttribute: array should be a Typed Array.");this.isBufferAttribute=!0,Object.defineProperty(this,"id",{value:_b++}),this.name="",this.array=e,this.itemSize=t,this.count=e!==void 0?e.length/t:0,this.normalized=n,this.usage=cm,this.updateRanges=[],this.gpuType=wn,this.version=0,this._normalizationScale=e!==void 0?Ml(e):void 0}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.name=e.name,this.array=new e.array.constructor(e.array),this.itemSize=e.itemSize,this.count=e.count,this.normalized=e.normalized,this.usage=e.usage,this.gpuType=e.gpuType,this._normalizationScale=e._normalizationScale,this}copyAt(e,t,n){e*=this.itemSize,n*=t.itemSize;for(let s=0,a=this.itemSize;s<a;s++)this.array[e+s]=t.array[n+s];return this}copyArray(e){return this.array.set(e),this}applyMatrix3(e){if(this.itemSize===2)for(let t=0,n=this.count;t<n;t++)Qr.fromBufferAttribute(this,t),Qr.applyMatrix3(e),this.setXY(t,Qr.x,Qr.y);else if(this.itemSize===3)for(let t=0,n=this.count;t<n;t++)Ot.fromBufferAttribute(this,t),Ot.applyMatrix3(e),this.setXYZ(t,Ot.x,Ot.y,Ot.z);return this}applyMatrix4(e){for(let t=0,n=this.count;t<n;t++)Ot.fromBufferAttribute(this,t),Ot.applyMatrix4(e),this.setXYZ(t,Ot.x,Ot.y,Ot.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)Ot.fromBufferAttribute(this,t),Ot.applyNormalMatrix(e),this.setXYZ(t,Ot.x,Ot.y,Ot.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)Ot.fromBufferAttribute(this,t),Ot.transformDirection(e),this.setXYZ(t,Ot.x,Ot.y,Ot.z);return this}set(e,t=0){return this.array.set(e,t),this}getComponent(e,t){let n=this.array[e*this.itemSize+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.array[e*this.itemSize+t]=n,this}getX(e){let t=this.array[e*this.itemSize];return this.normalized&&(t=this._denormalize(t)),t}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize]=t,this}getY(e){let t=this.array[e*this.itemSize+1];return this.normalized&&(t=this._denormalize(t)),t}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+1]=t,this}getZ(e){let t=this.array[e*this.itemSize+2];return this.normalized&&(t=this._denormalize(t)),t}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+2]=t,this}getW(e){let t=this.array[e*this.itemSize+3];return this.normalized&&(t=this._denormalize(t)),t}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+3]=t,this}setXY(e,t,n){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.array[e+0]=t,this.array[e+1]=n,this}setXYZ(e,t,n,s){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this}setXYZW(e,t,n,s,a){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),a=this._normalize(a)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this.array[e+3]=a,this}onUpload(e){return this.onUploadCallback=e,this}clone(){return new this.constructor(this.array,this.itemSize).copy(this)}toJSON(){const e={itemSize:this.itemSize,type:this.array.constructor.name,array:Array.from(this.array),normalized:this.normalized};return e.name=this.name,e.usage=this.usage,e.gpuType=this.gpuType,e}dispose(){this.dispatchEvent({type:"dispose"})}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):pd(e,this.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):md(e,this.array)}}class pm extends Tn{constructor(e,t,n){super(new Uint16Array(e),t,n)}}class mm extends Tn{constructor(e,t,n){super(new Uint32Array(e),t,n)}}class xt extends Tn{constructor(e,t,n){super(new Float32Array(e),t,n)}}const vb=new kn,za=new N,sc=new N;class wi{constructor(e=new N,t=-1){this.isSphere=!0,this.center=e,this.radius=t}set(e,t){return this.center.copy(e),this.radius=t,this}setFromPoints(e,t){const n=this.center;t!==void 0?n.copy(t):vb.setFromPoints(e).getCenter(n);let s=0;for(let a=0,r=e.length;a<r;a++)s=Math.max(s,n.distanceToSquared(e[a]));return this.radius=Math.sqrt(s),this}copy(e){return this.center.copy(e.center),this.radius=e.radius,this}isEmpty(){return this.radius<0}makeEmpty(){return this.center.set(0,0,0),this.radius=-1,this}containsPoint(e){return e.distanceToSquared(this.center)<=this.radius*this.radius}distanceToPoint(e){return e.distanceTo(this.center)-this.radius}intersectsSphere(e){const t=this.radius+e.radius;return e.center.distanceToSquared(this.center)<=t*t}intersectsBox(e){return e.intersectsSphere(this)}intersectsPlane(e){return Math.abs(e.distanceToPoint(this.center))<=this.radius}clampPoint(e,t){const n=this.center.distanceToSquared(e);return t.copy(e),n>this.radius*this.radius&&(t.sub(this.center).normalize(),t.multiplyScalar(this.radius).add(this.center)),t}getBoundingBox(e){return this.isEmpty()?(e.makeEmpty(),e):(e.set(this.center,this.center),e.expandByScalar(this.radius),e)}applyMatrix4(e){return this.center.applyMatrix4(e),this.radius=this.radius*e.getMaxScaleOnAxis(),this}translate(e){return this.center.add(e),this}expandByPoint(e){if(this.isEmpty())return this.center.copy(e),this.radius=0,this;za.subVectors(e,this.center);const t=za.lengthSq();if(t>this.radius*this.radius){const n=Math.sqrt(t),s=(n-this.radius)*.5;this.center.addScaledVector(za,s/n),this.radius+=s}return this}union(e){return e.isEmpty()?this:this.isEmpty()?(this.copy(e),this):(this.center.equals(e.center)===!0?this.radius=Math.max(this.radius,e.radius):(sc.subVectors(e.center,this.center).setLength(e.radius),this.expandByPoint(za.copy(e.center).add(sc)),this.expandByPoint(za.copy(e.center).sub(sc))),this)}equals(e){return e.center.equals(this.center)&&e.radius===this.radius}clone(){return new this.constructor().copy(this)}toJSON(){return{radius:this.radius,center:this.center.toArray()}}fromJSON(e){return this.radius=e.radius,this.center.fromArray(e.center),this}}let xb=0;const Bn=new Xe,ac=new St,Ys=new N,Rn=new kn,Ga=new kn,Qt=new N;class Yt extends us{constructor(){super(),this.isBufferGeometry=!0,Object.defineProperty(this,"id",{value:xb++}),this.uuid=Mi(),this.name="",this.type="BufferGeometry",this.index=null,this.indirect=null,this.indirectOffset=0,this.attributes={},this.morphAttributes={},this.morphTargetsRelative=!1,this.groups=[],this.boundingBox=null,this.boundingSphere=null,this.drawRange={start:0,count:1/0},this.userData={},this._transformed=!1}getIndex(){return this.index}setIndex(e){return Array.isArray(e)?this.index=new(F1(e)?mm:pm)(e,1):this.index=e,this}setIndirect(e,t=0){return this.indirect=e,this.indirectOffset=t,this}getIndirect(){return this.indirect}getAttribute(e){return this.attributes[e]}setAttribute(e,t){return this.attributes[e]=t,this}deleteAttribute(e){return delete this.attributes[e],this}hasAttribute(e){return this.attributes[e]!==void 0}addGroup(e,t,n=0){this.groups.push({start:e,count:t,materialIndex:n})}clearGroups(){this.groups=[]}setDrawRange(e,t){this.drawRange.start=e,this.drawRange.count=t}applyMatrix4(e){const t=this.attributes.position;t!==void 0&&(t.applyMatrix4(e),t.needsUpdate=!0);const n=this.attributes.normal;if(n!==void 0){const a=new Ye().getNormalMatrix(e);n.applyNormalMatrix(a),n.needsUpdate=!0}const s=this.attributes.tangent;return s!==void 0&&(s.transformDirection(e),s.needsUpdate=!0),this.boundingBox!==null&&this.computeBoundingBox(),this.boundingSphere!==null&&this.computeBoundingSphere(),this._transformed=!0,this}applyQuaternion(e){return Bn.makeRotationFromQuaternion(e),this.applyMatrix4(Bn),this}rotateX(e){return Bn.makeRotationX(e),this.applyMatrix4(Bn),this}rotateY(e){return Bn.makeRotationY(e),this.applyMatrix4(Bn),this}rotateZ(e){return Bn.makeRotationZ(e),this.applyMatrix4(Bn),this}translate(e,t,n){return Bn.makeTranslation(e,t,n),this.applyMatrix4(Bn),this}scale(e,t,n){return Bn.makeScale(e,t,n),this.applyMatrix4(Bn),this}lookAt(e){return ac.lookAt(e),ac.updateMatrix(),this.applyMatrix4(ac.matrix),this}center(){return this.computeBoundingBox(),this.boundingBox.getCenter(Ys).negate(),this.translate(Ys.x,Ys.y,Ys.z),this}setFromPoints(e){const t=this.getAttribute("position");if(t===void 0){const n=[];for(let s=0,a=e.length;s<a;s++){const r=e[s];n.push(r.x,r.y,r.z||0)}this.setAttribute("position",new xt(n,3))}else{const n=Math.min(e.length,t.count);for(let s=0;s<n;s++){const a=e[s];t.setXYZ(s,a.x,a.y,a.z||0)}e.length>t.count&&Ne("BufferGeometry: Buffer size too small for points data. Use .dispose() and create a new geometry."),t.needsUpdate=!0}return this}computeBoundingBox(){this.boundingBox===null&&(this.boundingBox=new kn);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){We("BufferGeometry.computeBoundingBox(): GLBufferAttribute requires a manual bounding box.",this),this.boundingBox.set(new N(-1/0,-1/0,-1/0),new N(1/0,1/0,1/0));return}if(e!==void 0){if(this.boundingBox.setFromBufferAttribute(e),t)for(let n=0,s=t.length;n<s;n++){const a=t[n];Rn.setFromBufferAttribute(a),this.morphTargetsRelative?(Qt.addVectors(this.boundingBox.min,Rn.min),this.boundingBox.expandByPoint(Qt),Qt.addVectors(this.boundingBox.max,Rn.max),this.boundingBox.expandByPoint(Qt)):(this.boundingBox.expandByPoint(Rn.min),this.boundingBox.expandByPoint(Rn.max))}}else this.boundingBox.makeEmpty();(isNaN(this.boundingBox.min.x)||isNaN(this.boundingBox.min.y)||isNaN(this.boundingBox.min.z))&&We('BufferGeometry.computeBoundingBox(): Computed min/max have NaN values. The "position" attribute is likely to have NaN values.',this)}computeBoundingSphere(){this.boundingSphere===null&&(this.boundingSphere=new wi);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){We("BufferGeometry.computeBoundingSphere(): GLBufferAttribute requires a manual bounding sphere.",this),this.boundingSphere.set(new N,1/0);return}if(e){const n=this.boundingSphere.center;if(Rn.setFromBufferAttribute(e),t)for(let a=0,r=t.length;a<r;a++){const o=t[a];Ga.setFromBufferAttribute(o),this.morphTargetsRelative?(Qt.addVectors(Rn.min,Ga.min),Rn.expandByPoint(Qt),Qt.addVectors(Rn.max,Ga.max),Rn.expandByPoint(Qt)):(Rn.expandByPoint(Ga.min),Rn.expandByPoint(Ga.max))}Rn.getCenter(n);let s=0;for(let a=0,r=e.count;a<r;a++)Qt.fromBufferAttribute(e,a),s=Math.max(s,n.distanceToSquared(Qt));if(t)for(let a=0,r=t.length;a<r;a++){const o=t[a],l=this.morphTargetsRelative;for(let c=0,h=o.count;c<h;c++)Qt.fromBufferAttribute(o,c),l&&(Ys.fromBufferAttribute(e,c),Qt.add(Ys)),s=Math.max(s,n.distanceToSquared(Qt))}this.boundingSphere.radius=Math.sqrt(s),isNaN(this.boundingSphere.radius)&&We('BufferGeometry.computeBoundingSphere(): Computed radius is NaN. The "position" attribute is likely to have NaN values.',this)}}computeTangents(){const e=this.index,t=this.attributes;if(e===null||t.position===void 0||t.normal===void 0||t.uv===void 0){We("BufferGeometry: .computeTangents() failed. Missing required attributes (index, position, normal or uv)");return}const n=t.position,s=t.normal,a=t.uv;let r=this.getAttribute("tangent");(r===void 0||r.count!==n.count)&&(r=new Tn(new Float32Array(4*n.count),4),this.setAttribute("tangent",r));const o=[],l=[],c=new Uint8Array(n.count);for(let D=0;D<n.count;D++)o[D]=new N,l[D]=new N;const h=new N,d=new N,u=new N,f=new Ee,g=new Ee,b=new Ee,m=new N,p=new N;function x(D,A,R){c[D]=c[A]=c[R]=1,h.fromBufferAttribute(n,D),d.fromBufferAttribute(n,A),u.fromBufferAttribute(n,R),f.fromBufferAttribute(a,D),g.fromBufferAttribute(a,A),b.fromBufferAttribute(a,R),d.sub(h),u.sub(h),g.sub(f),b.sub(f);const L=1/(g.x*b.y-b.x*g.y);isFinite(L)&&(m.copy(d).multiplyScalar(b.y).addScaledVector(u,-g.y).multiplyScalar(L),p.copy(u).multiplyScalar(g.x).addScaledVector(d,-b.x).multiplyScalar(L),o[D].add(m),o[A].add(m),o[R].add(m),l[D].add(p),l[A].add(p),l[R].add(p))}let y=this.groups;y.length===0&&(y=[{start:0,count:e.count}]);for(let D=0,A=y.length;D<A;++D){const R=y[D],L=R.start,F=R.count;for(let C=L,k=L+F;C<k;C+=3)x(e.getX(C+0),e.getX(C+1),e.getX(C+2))}const v=new N,S=new N,T=new N,_=new N;function M(D){T.fromBufferAttribute(s,D),_.copy(T);const A=o[D];v.copy(A),v.sub(T.multiplyScalar(T.dot(A))).normalize(),S.crossVectors(_,A);const L=S.dot(l[D])<0?-1:1;r.setXYZW(D,v.x,v.y,v.z,L)}for(let D=0,A=n.count;D<A;++D)c[D]&&M(D);this._transformed=!0}computeVertexNormals(){const e=this.index,t=this.getAttribute("position");if(t!==void 0){let n=this.getAttribute("normal");if(n===void 0||n.count!==t.count)n=new Tn(new Float32Array(t.count*3),3),this.setAttribute("normal",n);else for(let u=0,f=n.count;u<f;u++)n.setXYZ(u,0,0,0);const s=new N,a=new N,r=new N,o=new N,l=new N,c=new N,h=new N,d=new N;if(e)for(let u=0,f=e.count;u<f;u+=3){const g=e.getX(u+0),b=e.getX(u+1),m=e.getX(u+2);s.fromBufferAttribute(t,g),a.fromBufferAttribute(t,b),r.fromBufferAttribute(t,m),h.subVectors(r,a),d.subVectors(s,a),h.cross(d),o.fromBufferAttribute(n,g),l.fromBufferAttribute(n,b),c.fromBufferAttribute(n,m),o.add(h),l.add(h),c.add(h),n.setXYZ(g,o.x,o.y,o.z),n.setXYZ(b,l.x,l.y,l.z),n.setXYZ(m,c.x,c.y,c.z)}else for(let u=0,f=t.count;u<f;u+=3)s.fromBufferAttribute(t,u+0),a.fromBufferAttribute(t,u+1),r.fromBufferAttribute(t,u+2),h.subVectors(r,a),d.subVectors(s,a),h.cross(d),n.setXYZ(u+0,h.x,h.y,h.z),n.setXYZ(u+1,h.x,h.y,h.z),n.setXYZ(u+2,h.x,h.y,h.z);this.normalizeNormals(),n.needsUpdate=!0}}normalizeNormals(){const e=this.attributes.normal;for(let t=0,n=e.count;t<n;t++)Qt.fromBufferAttribute(e,t),Qt.normalize(),e.setXYZ(t,Qt.x,Qt.y,Qt.z)}toNonIndexed(){function e(o,l){const c=o.array,h=o.itemSize,d=o.normalized,u=new c.constructor(l.length*h);let f=0,g=0;for(let b=0,m=l.length;b<m;b++){o.isInterleavedBufferAttribute?f=l[b]*o.data.stride+o.offset:f=l[b]*h;for(let p=0;p<h;p++)u[g++]=c[f++]}return new Tn(u,h,d)}if(this.index===null)return Ne("BufferGeometry.toNonIndexed(): BufferGeometry is already non-indexed."),this;const t=new Yt,n=this.index.array,s=this.attributes;for(const o in s){const l=s[o],c=e(l,n);t.setAttribute(o,c)}const a=this.morphAttributes;for(const o in a){const l=[],c=a[o];for(let h=0,d=c.length;h<d;h++){const u=c[h],f=e(u,n);l.push(f)}t.morphAttributes[o]=l}t.morphTargetsRelative=this.morphTargetsRelative;const r=this.groups;for(let o=0,l=r.length;o<l;o++){const c=r[o];t.addGroup(c.start,c.count,c.materialIndex)}return t}toJSON(){const e={metadata:{version:4.7,type:"BufferGeometry",generator:"BufferGeometry.toJSON"}};if(e.uuid=this.uuid,e.type=this.parameters!==void 0&&this._transformed===!0?"BufferGeometry":this.type,e.name=this.name,Object.keys(this.userData).length>0&&(e.userData=this.userData),this.parameters!==void 0&&this._transformed!==!0){const l=this.parameters;for(const c in l)l[c]!==void 0&&(e[c]=l[c]);return e}e.data={attributes:{}};const t=this.index;t!==null&&(e.data.index={type:t.array.constructor.name,array:Array.prototype.slice.call(t.array)});const n=this.attributes;for(const l in n){const c=n[l];e.data.attributes[l]=c.toJSON(e.data)}const s={};let a=!1;for(const l in this.morphAttributes){const c=this.morphAttributes[l],h=[];for(let d=0,u=c.length;d<u;d++){const f=c[d];h.push(f.toJSON(e.data))}h.length>0&&(s[l]=h,a=!0)}a&&(e.data.morphAttributes=s,e.data.morphTargetsRelative=this.morphTargetsRelative);const r=this.groups;r.length>0&&(e.data.groups=JSON.parse(JSON.stringify(r)));const o=this.boundingSphere;return o!==null&&(e.data.boundingSphere=o.toJSON()),e}clone(){return new this.constructor().copy(this)}copy(e){this.index=null,this.attributes={},this.morphAttributes={},this.groups=[],this.boundingBox=null,this.boundingSphere=null;const t={};this.name=e.name;const n=e.index;n!==null&&this.setIndex(n.clone());const s=e.attributes;for(const c in s){const h=s[c];this.setAttribute(c,h.clone(t))}const a=e.morphAttributes;for(const c in a){const h=[],d=a[c];for(let u=0,f=d.length;u<f;u++)h.push(d[u].clone(t));this.morphAttributes[c]=h}this.morphTargetsRelative=e.morphTargetsRelative;const r=e.groups;for(let c=0,h=r.length;c<h;c++){const d=r[c];this.addGroup(d.start,d.count,d.materialIndex)}const o=e.boundingBox;o!==null&&(this.boundingBox=o.clone());const l=e.boundingSphere;return l!==null&&(this.boundingSphere=l.clone()),this.drawRange.start=e.drawRange.start,this.drawRange.count=e.drawRange.count,this.userData=e.userData,this._transformed=e._transformed,this}dispose(){this.dispatchEvent({type:"dispose"})}}class gm{constructor(e,t){this.isInterleavedBuffer=!0,this.array=e,this.stride=t,this.count=e!==void 0?e.length/t:0,this.usage=cm,this.updateRanges=[],this.version=0,this.uuid=Mi()}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.array=new e.array.constructor(e.array),this.count=e.count,this.stride=e.stride,this.usage=e.usage,this}copyAt(e,t,n){e*=this.stride,n*=t.stride;for(let s=0,a=this.stride;s<a;s++)this.array[e+s]=t.array[n+s];return this}set(e,t=0){return this.array.set(e,t),this}clone(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=Ou(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=this.array.slice(0).buffer);const n=new this.array.constructor(e.arrayBuffers[t]),s=new this.constructor(n,this.stride);return s.setUsage(this.usage),s}onUpload(e){return this.onUploadCallback=e,this}toJSON(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=Ou(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=Array.from(new Uint32Array(this.array.slice(0).buffer)));const n={uuid:this.uuid,buffer:t,type:this.array.constructor.name,stride:this.stride};return n.usage=this.usage,n}}function Ou(i){return i.buffer._uuid===void 0&&(i.buffer._uuid=Mi()),i.byteOffset===0&&i.byteLength===i.buffer.byteLength?i.buffer._uuid:i.buffer._uuid+":"+i.byteOffset+":"+i.byteLength}const mn=new N;class Dr{constructor(e,t,n,s=!1){this.isInterleavedBufferAttribute=!0,this.name="",this.data=e,this.itemSize=t,this.offset=n,this.normalized=s,this._normalizationScale=e!==void 0?Ml(e.array):void 0}get count(){return this.data.count}get array(){return this.data.array}set needsUpdate(e){this.data.needsUpdate=e}applyMatrix4(e){for(let t=0,n=this.data.count;t<n;t++)mn.fromBufferAttribute(this,t),mn.applyMatrix4(e),this.setXYZ(t,mn.x,mn.y,mn.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)mn.fromBufferAttribute(this,t),mn.applyNormalMatrix(e),this.setXYZ(t,mn.x,mn.y,mn.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)mn.fromBufferAttribute(this,t),mn.transformDirection(e),this.setXYZ(t,mn.x,mn.y,mn.z);return this}getComponent(e,t){let n=this.array[e*this.data.stride+this.offset+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.data.array[e*this.data.stride+this.offset+t]=n,this}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset]=t,this}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+1]=t,this}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+2]=t,this}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+3]=t,this}getX(e){let t=this.data.array[e*this.data.stride+this.offset];return this.normalized&&(t=this._denormalize(t)),t}getY(e){let t=this.data.array[e*this.data.stride+this.offset+1];return this.normalized&&(t=this._denormalize(t)),t}getZ(e){let t=this.data.array[e*this.data.stride+this.offset+2];return this.normalized&&(t=this._denormalize(t)),t}getW(e){let t=this.data.array[e*this.data.stride+this.offset+3];return this.normalized&&(t=this._denormalize(t)),t}setXY(e,t,n){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.data.array[e+0]=t,this.data.array[e+1]=n,this}setXYZ(e,t,n,s){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this}setXYZW(e,t,n,s,a){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),a=this._normalize(a)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this.data.array[e+3]=a,this}clone(e){if(e===void 0){al("InterleavedBufferAttribute.clone(): Cloning an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let a=0;a<this.itemSize;a++)t.push(this.data.array[s+a])}return new Tn(new this.array.constructor(t),this.itemSize,this.normalized)}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.clone(e)),new Dr(e.interleavedBuffers[this.data.uuid],this.itemSize,this.offset,this.normalized)}toJSON(e){if(e===void 0){al("InterleavedBufferAttribute.toJSON(): Serializing an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let a=0;a<this.itemSize;a++)t.push(this.data.array[s+a])}return{itemSize:this.itemSize,type:this.array.constructor.name,array:t,normalized:this.normalized}}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.toJSON(e)),{isInterleavedBufferAttribute:!0,itemSize:this.itemSize,data:this.data.uuid,offset:this.offset,normalized:this.normalized}}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):pd(e,this.data.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):md(e,this.data.array)}}const rc=new N,yb=new N,Sb=new Ye;class Bi{constructor(e=new N(1,0,0),t=0){this.isPlane=!0,this.normal=e,this.constant=t}set(e,t){return this.normal.copy(e),this.constant=t,this}setComponents(e,t,n,s){return this.normal.set(e,t,n),this.constant=s,this}setFromNormalAndCoplanarPoint(e,t){return this.normal.copy(e),this.constant=-t.dot(this.normal),this}setFromCoplanarPoints(e,t,n){const s=rc.subVectors(n,t).cross(yb.subVectors(e,t)).normalize();return this.setFromNormalAndCoplanarPoint(s,e),this}copy(e){return this.normal.copy(e.normal),this.constant=e.constant,this}normalize(){const e=1/this.normal.length();return this.normal.multiplyScalar(e),this.constant*=e,this}negate(){return this.constant*=-1,this.normal.negate(),this}distanceToPoint(e){return this.normal.dot(e)+this.constant}distanceToSphere(e){return this.distanceToPoint(e.center)-e.radius}projectPoint(e,t){return t.copy(e).addScaledVector(this.normal,-this.distanceToPoint(e))}intersectLine(e,t,n=!0){const s=e.delta(rc),a=this.normal.dot(s);if(a===0)return this.distanceToPoint(e.start)===0?t.copy(e.start):null;const r=-(e.start.dot(this.normal)+this.constant)/a;return n===!0&&(r<0||r>1)?null:t.copy(e.start).addScaledVector(s,r)}intersectsLine(e){const t=this.distanceToPoint(e.start),n=this.distanceToPoint(e.end);return t<0&&n>0||n<0&&t>0}intersectsBox(e){return e.intersectsPlane(this)}intersectsSphere(e){return e.intersectsPlane(this)}coplanarPoint(e){return e.copy(this.normal).multiplyScalar(-this.constant)}applyMatrix4(e,t){const n=t||Sb.getNormalMatrix(e),s=this.coplanarPoint(rc).applyMatrix4(e),a=this.normal.applyMatrix3(n).normalize();return this.constant=-s.dot(a),this}translate(e){return this.constant-=e.dot(this.normal),this}equals(e){return e.normal.equals(this.normal)&&e.constant===this.constant}clone(){return new this.constructor().copy(this)}toJSON(){return{normal:this.normal.toArray(),constant:this.constant}}fromJSON(e){return this.normal.fromArray(e.normal),this.constant=e.constant,this}}let Mb=0;class $n extends us{constructor(){super(),this.isMaterial=!0,Object.defineProperty(this,"id",{value:Mb++}),this.uuid=Mi(),this.name="",this.type="Material",this.blending=fr,this.side=ls,this.vertexColors=!1,this.opacity=1,this.transparent=!1,this.alphaHash=!1,this.blendSrc=Vp,this.blendDst=Wp,this.blendEquation=_i,this.blendSrcAlpha=null,this.blendDstAlpha=null,this.blendEquationAlpha=null,this.blendColor=new Ie(0,0,0),this.blendAlpha=0,this.depthFunc=Sr,this.depthTest=!0,this.depthWrite=!0,this.stencilWriteMask=255,this.stencilFunc=C1,this.stencilRef=0,this.stencilFuncMask=255,this.stencilFail=Hl,this.stencilZFail=Hl,this.stencilZPass=Hl,this.stencilWrite=!1,this.clippingPlanes=null,this.clipIntersection=!1,this.clipShadows=!1,this.shadowSide=null,this.colorWrite=!0,this.precision=null,this.polygonOffset=!1,this.polygonOffsetFactor=0,this.polygonOffsetUnits=0,this.dithering=!1,this.alphaToCoverage=!1,this.premultipliedAlpha=!1,this.forceSinglePass=!1,this.allowOverride=!0,this.visible=!0,this.toneMapped=!0,this.userData={},this.version=0,this._alphaTest=0}get alphaTest(){return this._alphaTest}set alphaTest(e){this._alphaTest>0!=e>0&&this.version++,this._alphaTest=e}onBeforeRender(){}onBeforeCompile(){}customProgramCacheKey(){return this.onBeforeCompile.toString()}setValues(e){if(e!==void 0)for(const t in e){const n=e[t];if(n===void 0){Ne(`Material: parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Ne(`Material: '${t}' is not a property of THREE.${this.type}.`);continue}s&&s.isColor?s.set(n):s&&s.isVector2&&n&&n.isVector2||s&&s.isEuler&&n&&n.isEuler||s&&s.isVector3&&n&&n.isVector3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";t&&(e={textures:{},images:{}});const n={metadata:{version:4.7,type:"Material",generator:"Material.toJSON"}};n.uuid=this.uuid,n.type=this.type,n.blending=this.blending,n.side=this.side,n.shadowSide=this.shadowSide,n.vertexColors=this.vertexColors,n.opacity=this.opacity,n.transparent=this.transparent,n.blendSrc=this.blendSrc,n.blendDst=this.blendDst,n.blendEquation=this.blendEquation,n.blendSrcAlpha=this.blendSrcAlpha,n.blendDstAlpha=this.blendDstAlpha,n.blendEquationAlpha=this.blendEquationAlpha,n.blendColor=this.blendColor.getHex(),n.blendAlpha=this.blendAlpha,n.depthFunc=this.depthFunc,n.depthTest=this.depthTest,n.depthWrite=this.depthWrite,n.colorWrite=this.colorWrite,n.clipIntersection=this.clipIntersection,n.clipShadows=this.clipShadows,n.stencilWriteMask=this.stencilWriteMask,n.stencilFunc=this.stencilFunc,n.stencilRef=this.stencilRef,n.stencilFuncMask=this.stencilFuncMask,n.stencilFail=this.stencilFail,n.stencilZFail=this.stencilZFail,n.stencilZPass=this.stencilZPass,n.stencilWrite=this.stencilWrite,n.polygonOffset=this.polygonOffset,n.polygonOffsetFactor=this.polygonOffsetFactor,n.polygonOffsetUnits=this.polygonOffsetUnits,n.dithering=this.dithering,n.alphaTest=this.alphaTest,n.alphaHash=this.alphaHash,n.alphaToCoverage=this.alphaToCoverage,n.premultipliedAlpha=this.premultipliedAlpha,n.forceSinglePass=this.forceSinglePass,n.allowOverride=this.allowOverride,n.visible=this.visible,n.toneMapped=this.toneMapped,n.name=this.name,this.color&&this.color.isColor&&(n.color=this.color.getHex()),this.roughness!==void 0&&(n.roughness=this.roughness),this.metalness!==void 0&&(n.metalness=this.metalness),this.sheen!==void 0&&(n.sheen=this.sheen),this.sheenColor&&this.sheenColor.isColor&&(n.sheenColor=this.sheenColor.getHex()),this.sheenRoughness!==void 0&&(n.sheenRoughness=this.sheenRoughness),this.emissive&&this.emissive.isColor&&(n.emissive=this.emissive.getHex()),this.emissiveIntensity!==void 0&&(n.emissiveIntensity=this.emissiveIntensity),this.specular&&this.specular.isColor&&(n.specular=this.specular.getHex()),this.specularIntensity!==void 0&&(n.specularIntensity=this.specularIntensity),this.specularColor&&this.specularColor.isColor&&(n.specularColor=this.specularColor.getHex()),this.shininess!==void 0&&(n.shininess=this.shininess),this.clearcoat!==void 0&&(n.clearcoat=this.clearcoat),this.clearcoatRoughness!==void 0&&(n.clearcoatRoughness=this.clearcoatRoughness),this.diffuseRoughness!==void 0&&(n.diffuseRoughness=this.diffuseRoughness),this.diffuseRoughnessMap&&this.diffuseRoughnessMap.isTexture&&(n.diffuseRoughnessMap=this.diffuseRoughnessMap.toJSON(e).uuid),this.clearcoatMap&&this.clearcoatMap.isTexture&&(n.clearcoatMap=this.clearcoatMap.toJSON(e).uuid),this.clearcoatRoughnessMap&&this.clearcoatRoughnessMap.isTexture&&(n.clearcoatRoughnessMap=this.clearcoatRoughnessMap.toJSON(e).uuid),this.clearcoatNormalMap&&this.clearcoatNormalMap.isTexture&&(n.clearcoatNormalMap=this.clearcoatNormalMap.toJSON(e).uuid,n.clearcoatNormalScale=this.clearcoatNormalScale.toArray()),this.sheenColorMap&&this.sheenColorMap.isTexture&&(n.sheenColorMap=this.sheenColorMap.toJSON(e).uuid),this.sheenRoughnessMap&&this.sheenRoughnessMap.isTexture&&(n.sheenRoughnessMap=this.sheenRoughnessMap.toJSON(e).uuid),this.dispersion!==void 0&&(n.dispersion=this.dispersion),this.retroreflectivity!==void 0&&(n.retroreflectivity=this.retroreflectivity),this.iridescence!==void 0&&(n.iridescence=this.iridescence),this.iridescenceIOR!==void 0&&(n.iridescenceIOR=this.iridescenceIOR),this.iridescenceThicknessMinimum!==void 0&&(n.iridescenceThicknessMinimum=this.iridescenceThicknessMinimum),this.iridescenceThicknessMaximum!==void 0&&(n.iridescenceThicknessMaximum=this.iridescenceThicknessMaximum),this.iridescenceMap&&this.iridescenceMap.isTexture&&(n.iridescenceMap=this.iridescenceMap.toJSON(e).uuid),this.iridescenceThicknessMap&&this.iridescenceThicknessMap.isTexture&&(n.iridescenceThicknessMap=this.iridescenceThicknessMap.toJSON(e).uuid),this.anisotropy!==void 0&&(n.anisotropy=this.anisotropy),this.anisotropyRotation!==void 0&&(n.anisotropyRotation=this.anisotropyRotation),this.anisotropyMap&&this.anisotropyMap.isTexture&&(n.anisotropyMap=this.anisotropyMap.toJSON(e).uuid),this.map&&this.map.isTexture&&(n.map=this.map.toJSON(e).uuid),this.matcap&&this.matcap.isTexture&&(n.matcap=this.matcap.toJSON(e).uuid),this.alphaMap&&this.alphaMap.isTexture&&(n.alphaMap=this.alphaMap.toJSON(e).uuid),this.lightMap&&this.lightMap.isTexture&&(n.lightMap=this.lightMap.toJSON(e).uuid,n.lightMapIntensity=this.lightMapIntensity),this.aoMap&&this.aoMap.isTexture&&(n.aoMap=this.aoMap.toJSON(e).uuid,n.aoMapIntensity=this.aoMapIntensity),this.bumpMap&&this.bumpMap.isTexture&&(n.bumpMap=this.bumpMap.toJSON(e).uuid,n.bumpScale=this.bumpScale),this.normalMap&&this.normalMap.isTexture&&(n.normalMap=this.normalMap.toJSON(e).uuid,n.normalMapType=this.normalMapType,n.normalScale=this.normalScale.toArray()),this.displacementMap&&this.displacementMap.isTexture&&(n.displacementMap=this.displacementMap.toJSON(e).uuid,n.displacementScale=this.displacementScale,n.displacementBias=this.displacementBias),this.roughnessMap&&this.roughnessMap.isTexture&&(n.roughnessMap=this.roughnessMap.toJSON(e).uuid),this.metalnessMap&&this.metalnessMap.isTexture&&(n.metalnessMap=this.metalnessMap.toJSON(e).uuid),this.emissiveMap&&this.emissiveMap.isTexture&&(n.emissiveMap=this.emissiveMap.toJSON(e).uuid),this.specularMap&&this.specularMap.isTexture&&(n.specularMap=this.specularMap.toJSON(e).uuid),this.specularIntensityMap&&this.specularIntensityMap.isTexture&&(n.specularIntensityMap=this.specularIntensityMap.toJSON(e).uuid),this.specularColorMap&&this.specularColorMap.isTexture&&(n.specularColorMap=this.specularColorMap.toJSON(e).uuid),this.envMap&&this.envMap.isTexture&&(n.envMap=this.envMap.toJSON(e).uuid,this.combine!==void 0&&(n.combine=this.combine)),this.envMapRotation!==void 0&&(n.envMapRotation=this.envMapRotation.toArray()),this.envMapIntensity!==void 0&&(n.envMapIntensity=this.envMapIntensity),this.reflectivity!==void 0&&(n.reflectivity=this.reflectivity),this.refractionRatio!==void 0&&(n.refractionRatio=this.refractionRatio),this.gradientMap&&this.gradientMap.isTexture&&(n.gradientMap=this.gradientMap.toJSON(e).uuid),this.transmission!==void 0&&(n.transmission=this.transmission),this.transmissionMap&&this.transmissionMap.isTexture&&(n.transmissionMap=this.transmissionMap.toJSON(e).uuid),this.thickness!==void 0&&(n.thickness=this.thickness),this.thicknessMap&&this.thicknessMap.isTexture&&(n.thicknessMap=this.thicknessMap.toJSON(e).uuid),this.attenuationDistance!==void 0&&(n.attenuationDistance=this.attenuationDistance),this.attenuationColor!==void 0&&(n.attenuationColor=this.attenuationColor.getHex()),this.size!==void 0&&(n.size=this.size),this.sizeAttenuation!==void 0&&(n.sizeAttenuation=this.sizeAttenuation),Array.isArray(this.clippingPlanes)&&this.clippingPlanes.length>0&&(n.clippingPlanes=this.clippingPlanes.map(a=>a.toJSON())),this.rotation!==void 0&&(n.rotation=this.rotation),this.depthPacking!==void 0&&(n.depthPacking=this.depthPacking),this.linewidth!==void 0&&(n.linewidth=this.linewidth),this.linecap!==void 0&&(n.linecap=this.linecap),this.linejoin!==void 0&&(n.linejoin=this.linejoin),this.dashSize!==void 0&&(n.dashSize=this.dashSize),this.gapSize!==void 0&&(n.gapSize=this.gapSize),this.scale!==void 0&&(n.scale=this.scale),this.wireframe!==void 0&&(n.wireframe=this.wireframe),this.wireframeLinewidth!==void 0&&(n.wireframeLinewidth=this.wireframeLinewidth),this.wireframeLinecap!==void 0&&(n.wireframeLinecap=this.wireframeLinecap),this.wireframeLinejoin!==void 0&&(n.wireframeLinejoin=this.wireframeLinejoin),this.flatShading!==void 0&&(n.flatShading=this.flatShading),this.fog!==void 0&&(n.fog=this.fog),Object.keys(this.userData).length>0&&(n.userData=this.userData);function s(a){const r=[];for(const o in a){const l=a[o];delete l.metadata,r.push(l)}return r}if(t){const a=s(e.textures),r=s(e.images);a.length>0&&(n.textures=a),r.length>0&&(n.images=r)}return n}fromJSON(e,t){if(e.uuid!==void 0&&(this.uuid=e.uuid),e.name!==void 0&&(this.name=e.name),e.color!==void 0&&this.color!==void 0&&this.color.setHex(e.color),e.roughness!==void 0&&(this.roughness=e.roughness),e.metalness!==void 0&&(this.metalness=e.metalness),e.sheen!==void 0&&(this.sheen=e.sheen),e.sheenColor!==void 0&&(this.sheenColor=new Ie().setHex(e.sheenColor)),e.sheenRoughness!==void 0&&(this.sheenRoughness=e.sheenRoughness),e.emissive!==void 0&&this.emissive!==void 0&&this.emissive.setHex(e.emissive),e.specular!==void 0&&this.specular!==void 0&&this.specular.setHex(e.specular),e.specularIntensity!==void 0&&(this.specularIntensity=e.specularIntensity),e.specularColor!==void 0&&this.specularColor!==void 0&&this.specularColor.setHex(e.specularColor),e.shininess!==void 0&&(this.shininess=e.shininess),e.clearcoat!==void 0&&(this.clearcoat=e.clearcoat),e.clearcoatRoughness!==void 0&&(this.clearcoatRoughness=e.clearcoatRoughness),e.diffuseRoughness!==void 0&&(this.diffuseRoughness=e.diffuseRoughness),e.dispersion!==void 0&&(this.dispersion=e.dispersion),e.retroreflectivity!==void 0&&(this.retroreflectivity=e.retroreflectivity),e.iridescence!==void 0&&(this.iridescence=e.iridescence),e.iridescenceIOR!==void 0&&(this.iridescenceIOR=e.iridescenceIOR),e.iridescenceThicknessMinimum!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum),e.iridescenceThicknessMaximum!==void 0&&(this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum),e.iridescenceThicknessRange!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessRange[0],this.iridescenceThicknessMaximum=e.iridescenceThicknessRange[1]),e.transmission!==void 0&&(this.transmission=e.transmission),e.thickness!==void 0&&(this.thickness=e.thickness),e.attenuationDistance!==void 0&&(this.attenuationDistance=e.attenuationDistance),e.attenuationColor!==void 0&&this.attenuationColor!==void 0&&this.attenuationColor.setHex(e.attenuationColor),e.anisotropy!==void 0&&(this.anisotropy=e.anisotropy),e.anisotropyRotation!==void 0&&(this.anisotropyRotation=e.anisotropyRotation),e.fog!==void 0&&(this.fog=e.fog),e.flatShading!==void 0&&(this.flatShading=e.flatShading),e.blending!==void 0&&(this.blending=e.blending),e.combine!==void 0&&(this.combine=e.combine),e.side!==void 0&&(this.side=e.side),e.shadowSide!==void 0&&(this.shadowSide=e.shadowSide),e.opacity!==void 0&&(this.opacity=e.opacity),e.transparent!==void 0&&(this.transparent=e.transparent),e.alphaTest!==void 0&&(this.alphaTest=e.alphaTest),e.alphaHash!==void 0&&(this.alphaHash=e.alphaHash),e.depthFunc!==void 0&&(this.depthFunc=e.depthFunc),e.depthTest!==void 0&&(this.depthTest=e.depthTest),e.depthWrite!==void 0&&(this.depthWrite=e.depthWrite),e.colorWrite!==void 0&&(this.colorWrite=e.colorWrite),e.clippingPlanes!==void 0&&(this.clippingPlanes=e.clippingPlanes.map(n=>new Bi().fromJSON(n))),e.clipIntersection!==void 0&&(this.clipIntersection=e.clipIntersection),e.clipShadows!==void 0&&(this.clipShadows=e.clipShadows),e.depthPacking!==void 0&&(this.depthPacking=e.depthPacking),e.blendSrc!==void 0&&(this.blendSrc=e.blendSrc),e.blendDst!==void 0&&(this.blendDst=e.blendDst),e.blendEquation!==void 0&&(this.blendEquation=e.blendEquation),e.blendSrcAlpha!==void 0&&(this.blendSrcAlpha=e.blendSrcAlpha),e.blendDstAlpha!==void 0&&(this.blendDstAlpha=e.blendDstAlpha),e.blendEquationAlpha!==void 0&&(this.blendEquationAlpha=e.blendEquationAlpha),e.blendColor!==void 0&&this.blendColor!==void 0&&this.blendColor.setHex(e.blendColor),e.blendAlpha!==void 0&&(this.blendAlpha=e.blendAlpha),e.stencilWriteMask!==void 0&&(this.stencilWriteMask=e.stencilWriteMask),e.stencilFunc!==void 0&&(this.stencilFunc=e.stencilFunc),e.stencilRef!==void 0&&(this.stencilRef=e.stencilRef),e.stencilFuncMask!==void 0&&(this.stencilFuncMask=e.stencilFuncMask),e.stencilFail!==void 0&&(this.stencilFail=e.stencilFail),e.stencilZFail!==void 0&&(this.stencilZFail=e.stencilZFail),e.stencilZPass!==void 0&&(this.stencilZPass=e.stencilZPass),e.stencilWrite!==void 0&&(this.stencilWrite=e.stencilWrite),e.wireframe!==void 0&&(this.wireframe=e.wireframe),e.wireframeLinewidth!==void 0&&(this.wireframeLinewidth=e.wireframeLinewidth),e.wireframeLinecap!==void 0&&(this.wireframeLinecap=e.wireframeLinecap),e.wireframeLinejoin!==void 0&&(this.wireframeLinejoin=e.wireframeLinejoin),e.rotation!==void 0&&(this.rotation=e.rotation),e.linewidth!==void 0&&(this.linewidth=e.linewidth),e.linecap!==void 0&&(this.linecap=e.linecap),e.linejoin!==void 0&&(this.linejoin=e.linejoin),e.dashSize!==void 0&&(this.dashSize=e.dashSize),e.gapSize!==void 0&&(this.gapSize=e.gapSize),e.scale!==void 0&&(this.scale=e.scale),e.polygonOffset!==void 0&&(this.polygonOffset=e.polygonOffset),e.polygonOffsetFactor!==void 0&&(this.polygonOffsetFactor=e.polygonOffsetFactor),e.polygonOffsetUnits!==void 0&&(this.polygonOffsetUnits=e.polygonOffsetUnits),e.dithering!==void 0&&(this.dithering=e.dithering),e.alphaToCoverage!==void 0&&(this.alphaToCoverage=e.alphaToCoverage),e.premultipliedAlpha!==void 0&&(this.premultipliedAlpha=e.premultipliedAlpha),e.forceSinglePass!==void 0&&(this.forceSinglePass=e.forceSinglePass),e.allowOverride!==void 0&&(this.allowOverride=e.allowOverride),e.visible!==void 0&&(this.visible=e.visible),e.toneMapped!==void 0&&(this.toneMapped=e.toneMapped),e.userData!==void 0&&(this.userData=e.userData),e.vertexColors!==void 0&&(typeof e.vertexColors=="number"?this.vertexColors=e.vertexColors>0:this.vertexColors=e.vertexColors),e.size!==void 0&&(this.size=e.size),e.sizeAttenuation!==void 0&&(this.sizeAttenuation=e.sizeAttenuation),e.map!==void 0&&(this.map=t[e.map]||null),e.matcap!==void 0&&(this.matcap=t[e.matcap]||null),e.alphaMap!==void 0&&(this.alphaMap=t[e.alphaMap]||null),e.bumpMap!==void 0&&(this.bumpMap=t[e.bumpMap]||null),e.bumpScale!==void 0&&(this.bumpScale=e.bumpScale),e.normalMap!==void 0&&(this.normalMap=t[e.normalMap]||null),e.normalMapType!==void 0&&(this.normalMapType=e.normalMapType),e.normalScale!==void 0){let n=e.normalScale;Array.isArray(n)===!1&&(n=[n,n]),this.normalScale=new Ee().fromArray(n)}return e.displacementMap!==void 0&&(this.displacementMap=t[e.displacementMap]||null),e.displacementScale!==void 0&&(this.displacementScale=e.displacementScale),e.displacementBias!==void 0&&(this.displacementBias=e.displacementBias),e.roughnessMap!==void 0&&(this.roughnessMap=t[e.roughnessMap]||null),e.metalnessMap!==void 0&&(this.metalnessMap=t[e.metalnessMap]||null),e.emissiveMap!==void 0&&(this.emissiveMap=t[e.emissiveMap]||null),e.emissiveIntensity!==void 0&&(this.emissiveIntensity=e.emissiveIntensity),e.specularMap!==void 0&&(this.specularMap=t[e.specularMap]||null),e.specularIntensityMap!==void 0&&(this.specularIntensityMap=t[e.specularIntensityMap]||null),e.specularColorMap!==void 0&&(this.specularColorMap=t[e.specularColorMap]||null),e.envMap!==void 0&&(this.envMap=t[e.envMap]||null),e.envMapRotation!==void 0&&this.envMapRotation.fromArray(e.envMapRotation),e.envMapIntensity!==void 0&&(this.envMapIntensity=e.envMapIntensity),e.reflectivity!==void 0&&(this.reflectivity=e.reflectivity),e.refractionRatio!==void 0&&(this.refractionRatio=e.refractionRatio),e.lightMap!==void 0&&(this.lightMap=t[e.lightMap]||null),e.lightMapIntensity!==void 0&&(this.lightMapIntensity=e.lightMapIntensity),e.aoMap!==void 0&&(this.aoMap=t[e.aoMap]||null),e.aoMapIntensity!==void 0&&(this.aoMapIntensity=e.aoMapIntensity),e.gradientMap!==void 0&&(this.gradientMap=t[e.gradientMap]||null),e.clearcoatMap!==void 0&&(this.clearcoatMap=t[e.clearcoatMap]||null),e.clearcoatRoughnessMap!==void 0&&(this.clearcoatRoughnessMap=t[e.clearcoatRoughnessMap]||null),e.clearcoatNormalMap!==void 0&&(this.clearcoatNormalMap=t[e.clearcoatNormalMap]||null),e.clearcoatNormalScale!==void 0&&(this.clearcoatNormalScale=new Ee().fromArray(e.clearcoatNormalScale)),e.diffuseRoughnessMap!==void 0&&(this.diffuseRoughnessMap=t[e.diffuseRoughnessMap]||null),e.iridescenceMap!==void 0&&(this.iridescenceMap=t[e.iridescenceMap]||null),e.iridescenceThicknessMap!==void 0&&(this.iridescenceThicknessMap=t[e.iridescenceThicknessMap]||null),e.transmissionMap!==void 0&&(this.transmissionMap=t[e.transmissionMap]||null),e.thicknessMap!==void 0&&(this.thicknessMap=t[e.thicknessMap]||null),e.anisotropyMap!==void 0&&(this.anisotropyMap=t[e.anisotropyMap]||null),e.sheenColorMap!==void 0&&(this.sheenColorMap=t[e.sheenColorMap]||null),e.sheenRoughnessMap!==void 0&&(this.sheenRoughnessMap=t[e.sheenRoughnessMap]||null),this}clone(){return new this.constructor().copy(this)}copy(e){this.name=e.name,this.blending=e.blending,this.side=e.side,this.vertexColors=e.vertexColors,this.opacity=e.opacity,this.transparent=e.transparent,this.blendSrc=e.blendSrc,this.blendDst=e.blendDst,this.blendEquation=e.blendEquation,this.blendSrcAlpha=e.blendSrcAlpha,this.blendDstAlpha=e.blendDstAlpha,this.blendEquationAlpha=e.blendEquationAlpha,this.blendColor.copy(e.blendColor),this.blendAlpha=e.blendAlpha,this.depthFunc=e.depthFunc,this.depthTest=e.depthTest,this.depthWrite=e.depthWrite,this.stencilWriteMask=e.stencilWriteMask,this.stencilFunc=e.stencilFunc,this.stencilRef=e.stencilRef,this.stencilFuncMask=e.stencilFuncMask,this.stencilFail=e.stencilFail,this.stencilZFail=e.stencilZFail,this.stencilZPass=e.stencilZPass,this.stencilWrite=e.stencilWrite;const t=e.clippingPlanes;let n=null;if(t!==null){const s=t.length;n=new Array(s);for(let a=0;a!==s;++a)n[a]=t[a].clone()}return this.clippingPlanes=n,this.clipIntersection=e.clipIntersection,this.clipShadows=e.clipShadows,this.shadowSide=e.shadowSide,this.colorWrite=e.colorWrite,this.precision=e.precision,this.polygonOffset=e.polygonOffset,this.polygonOffsetFactor=e.polygonOffsetFactor,this.polygonOffsetUnits=e.polygonOffsetUnits,this.dithering=e.dithering,this.alphaTest=e.alphaTest,this.alphaHash=e.alphaHash,this.alphaToCoverage=e.alphaToCoverage,this.premultipliedAlpha=e.premultipliedAlpha,this.forceSinglePass=e.forceSinglePass,this.allowOverride=e.allowOverride,this.visible=e.visible,this.toneMapped=e.toneMapped,this.userData=JSON.parse(JSON.stringify(e.userData)),this}dispose(){this.dispatchEvent({type:"dispose"})}set needsUpdate(e){e===!0&&this.version++}}class bm extends $n{constructor(e){super(),this.isSpriteMaterial=!0,this.type="SpriteMaterial",this.color=new Ie(16777215),this.map=null,this.alphaMap=null,this.rotation=0,this.sizeAttenuation=!0,this.transparent=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.rotation=e.rotation,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}let Js;const Ha=new N,Zs=new N,Qs=new N,ea=new Ee,Va=new Ee,_m=new Xe,eo=new N,Wa=new N,to=new N,ku=new Ee,oc=new Ee,Bu=new Ee;class wb extends St{constructor(e=new bm){if(super(),this.isSprite=!0,this.type="Sprite",Js===void 0){Js=new Yt;const t=new Float32Array([-.5,-.5,0,0,0,.5,-.5,0,1,0,.5,.5,0,1,1,-.5,.5,0,0,1]),n=new gm(t,5);Js.setIndex([0,1,2,0,2,3]),Js.setAttribute("position",new Dr(n,3,0,!1)),Js.setAttribute("uv",new Dr(n,2,3,!1))}this.geometry=Js,this.material=e,this.center=new Ee(.5,.5),this.count=1}intersectsFrustum(e){return e.intersectsSprite(this)}raycast(e,t){e.camera===null&&We('Sprite: "Raycaster.camera" needs to be set in order to raycast against sprites.'),Zs.setFromMatrixScale(this.matrixWorld),_m.copy(e.camera.matrixWorld),this.modelViewMatrix.multiplyMatrices(e.camera.matrixWorldInverse,this.matrixWorld),Qs.setFromMatrixPosition(this.modelViewMatrix),e.camera.isPerspectiveCamera&&this.material.sizeAttenuation===!1&&Zs.multiplyScalar(-Qs.z);const n=this.material.rotation;let s,a;n!==0&&(a=Math.cos(n),s=Math.sin(n));const r=this.center;no(eo.set(-.5,-.5,0),Qs,r,Zs,s,a),no(Wa.set(.5,-.5,0),Qs,r,Zs,s,a),no(to.set(.5,.5,0),Qs,r,Zs,s,a),ku.set(0,0),oc.set(1,0),Bu.set(1,1);let o=e.ray.intersectTriangle(eo,Wa,to,!1,Ha);if(o===null&&(no(Wa.set(-.5,.5,0),Qs,r,Zs,s,a),oc.set(0,1),o=e.ray.intersectTriangle(eo,to,Wa,!1,Ha),o===null))return;const l=e.ray.origin.distanceTo(Ha);l<e.near||l>e.far||t.push({distance:l,point:Ha.clone(),uv:Vn.getInterpolation(Ha,eo,Wa,to,ku,oc,Bu,new Ee),face:null,object:this})}copy(e,t){return super.copy(e,t),e.center!==void 0&&this.center.copy(e.center),this.material=e.material,this}toJSON(e){const t=super.toJSON(e);return t.object.center=this.center.toArray(),t}}function no(i,e,t,n,s,a){ea.subVectors(i,t).addScalar(.5).multiply(n),s!==void 0?(Va.x=a*ea.x-s*ea.y,Va.y=s*ea.x+a*ea.y):Va.copy(ea),i.copy(e),i.x+=Va.x,i.y+=Va.y,i.applyMatrix4(_m)}const Di=new N,lc=new N,io=new N,so=new N;class Pa{constructor(e=new N,t=new N(0,0,-1)){this.origin=e,this.direction=t}set(e,t){return this.origin.copy(e),this.direction.copy(t),this}copy(e){return this.origin.copy(e.origin),this.direction.copy(e.direction),this}at(e,t){return t.copy(this.origin).addScaledVector(this.direction,e)}lookAt(e){return this.direction.copy(e).sub(this.origin).normalize(),this}recast(e){return this.origin.copy(this.at(e,Di)),this}closestPointToPoint(e,t){t.subVectors(e,this.origin);const n=t.dot(this.direction);return n<0?t.copy(this.origin):t.copy(this.origin).addScaledVector(this.direction,n)}distanceToPoint(e){return Math.sqrt(this.distanceSqToPoint(e))}distanceSqToPoint(e){const t=Di.subVectors(e,this.origin).dot(this.direction);return t<0?this.origin.distanceToSquared(e):(Di.copy(this.origin).addScaledVector(this.direction,t),Di.distanceToSquared(e))}distanceSqToSegment(e,t,n,s){lc.copy(e).add(t).multiplyScalar(.5),io.copy(t).sub(e).normalize(),so.copy(this.origin).sub(lc);const a=e.distanceTo(t)*.5,r=-this.direction.dot(io),o=so.dot(this.direction),l=-so.dot(io),c=so.lengthSq(),h=Math.abs(1-r*r);let d,u,f,g;if(h>0)if(d=r*l-o,u=r*o-l,g=a*h,d>=0)if(u>=-g)if(u<=g){const b=1/h;d*=b,u*=b,f=d*(d+r*u+2*o)+u*(r*d+u+2*l)+c}else u=a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;else u=-a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;else u<=-g?(d=Math.max(0,-(-r*a+o)),u=d>0?-a:Math.min(Math.max(-a,-l),a),f=-d*d+u*(u+2*l)+c):u<=g?(d=0,u=Math.min(Math.max(-a,-l),a),f=u*(u+2*l)+c):(d=Math.max(0,-(r*a+o)),u=d>0?a:Math.min(Math.max(-a,-l),a),f=-d*d+u*(u+2*l)+c);else u=r>0?-a:a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;return n&&n.copy(this.origin).addScaledVector(this.direction,d),s&&s.copy(lc).addScaledVector(io,u),f}intersectSphere(e,t){if(e.radius<0)return null;Di.subVectors(e.center,this.origin);const n=Di.dot(this.direction),s=Di.dot(Di)-n*n,a=e.radius*e.radius;if(s>a)return null;const r=Math.sqrt(a-s),o=n-r,l=n+r;return l<0?null:o<0?this.at(l,t):this.at(o,t)}intersectsSphere(e){return e.radius<0?!1:this.distanceSqToPoint(e.center)<=e.radius*e.radius}distanceToPlane(e){const t=e.normal.dot(this.direction);if(t===0)return e.distanceToPoint(this.origin)===0?0:null;const n=-(this.origin.dot(e.normal)+e.constant)/t;return n>=0?n:null}intersectPlane(e,t){const n=this.distanceToPlane(e);return n===null?null:this.at(n,t)}intersectsPlane(e){const t=e.distanceToPoint(this.origin);return t===0||e.normal.dot(this.direction)*t<0}intersectBox(e,t){let n,s,a,r,o,l;const c=1/this.direction.x,h=1/this.direction.y,d=1/this.direction.z,u=this.origin;return c>=0?(n=(e.min.x-u.x)*c,s=(e.max.x-u.x)*c):(n=(e.max.x-u.x)*c,s=(e.min.x-u.x)*c),h>=0?(a=(e.min.y-u.y)*h,r=(e.max.y-u.y)*h):(a=(e.max.y-u.y)*h,r=(e.min.y-u.y)*h),n>r||a>s||((a>n||isNaN(n))&&(n=a),(r<s||isNaN(s))&&(s=r),d>=0?(o=(e.min.z-u.z)*d,l=(e.max.z-u.z)*d):(o=(e.max.z-u.z)*d,l=(e.min.z-u.z)*d),n>l||o>s)||((o>n||n!==n)&&(n=o),(l<s||s!==s)&&(s=l),s<0)?null:this.at(n>=0?n:s,t)}intersectsBox(e){return this.intersectBox(e,Di)!==null}intersectTriangle(e,t,n,s,a){const r=this.origin,o=this.direction,l=o.x,c=o.y,h=o.z,d=e.x-r.x,u=e.y-r.y,f=e.z-r.z,g=t.x-r.x,b=t.y-r.y,m=t.z-r.z,p=n.x-r.x,x=n.y-r.y,y=n.z-r.z,v=Math.abs(l),S=Math.abs(c),T=Math.abs(h);let _,M,D,A,R,L,F,C,k,z,H,J;if(v>=S&&v>=T?(D=l,L=d,k=g,J=p,l>=0?(_=c,M=h,A=u,R=f,F=b,C=m,z=x,H=y):(_=h,M=c,A=f,R=u,F=m,C=b,z=y,H=x)):S>=T?(D=c,L=u,k=b,J=x,c>=0?(_=h,M=l,A=f,R=d,F=m,C=g,z=y,H=p):(_=l,M=h,A=d,R=f,F=g,C=m,z=p,H=y)):(D=h,L=f,k=m,J=y,h>=0?(_=l,M=c,A=d,R=u,F=g,C=b,z=p,H=x):(_=c,M=l,A=u,R=d,F=b,C=g,z=x,H=p)),D===0)return null;const G=_/D,j=M/D,ee=1/D,he=A-G*L,re=R-j*L,V=F-G*k,se=C-j*k,me=z-G*J,we=H-j*J,le=me*se-we*V,_e=he*we-re*me,ne=V*re-se*he;if(s){if(le<0||_e<0||ne<0)return null}else if((le<0||_e<0||ne<0)&&(le>0||_e>0||ne>0))return null;const ie=le+_e+ne;if(ie===0)return null;const ae=ee*(le*L+_e*k+ne*J);return(ie>0?ae<0:ae>0)?null:this.at(ae/ie,a)}applyMatrix4(e){return this.origin.applyMatrix4(e),this.direction.transformDirection(e),this}equals(e){return e.origin.equals(this.origin)&&e.direction.equals(this.direction)}clone(){return new this.constructor().copy(this)}}class Kn extends $n{constructor(e){super(),this.isMeshBasicMaterial=!0,this.type="MeshBasicMaterial",this.color=new Ie(16777215),this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.specularMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new hs,this.combine=qp,this.reflectivity=1,this.refractionRatio=.98,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.specularMap=e.specularMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.combine=e.combine,this.reflectivity=e.reflectivity,this.refractionRatio=e.refractionRatio,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.fog=e.fog,this}}const zu=new Xe,vs=new Pa,ao=new wi,Gu=new N,ro=new N,oo=new N,lo=new N,cc=new N,co=new N,Hu=new N,ho=new N;class it extends St{constructor(e=new Yt,t=new Kn){super(),this.isMesh=!0,this.type="Mesh",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.count=1,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}getVertexPosition(e,t){const n=this.geometry,s=n.attributes.position,a=n.morphAttributes.position,r=n.morphTargetsRelative;t.fromBufferAttribute(s,e);const o=this.morphTargetInfluences;if(a&&o){co.set(0,0,0);for(let l=0,c=a.length;l<c;l++){const h=o[l],d=a[l];h!==0&&(cc.fromBufferAttribute(d,e),r?co.addScaledVector(cc,h):co.addScaledVector(cc.sub(t),h))}t.add(co)}return t}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.material,a=this.matrixWorld;s!==void 0&&(n.boundingSphere===null&&n.computeBoundingSphere(),ao.copy(n.boundingSphere),ao.applyMatrix4(a),vs.copy(e.ray).recast(e.near),!(ao.containsPoint(vs.origin)===!1&&(vs.intersectSphere(ao,Gu)===null||vs.origin.distanceToSquared(Gu)>(e.far-e.near)**2))&&(zu.copy(a).invert(),vs.copy(e.ray).applyMatrix4(zu),!(n.boundingBox!==null&&vs.intersectsBox(n.boundingBox)===!1)&&this._computeIntersections(e,t,vs)))}_computeIntersections(e,t,n){let s;const a=this.geometry,r=this.material,o=a.index,l=a.attributes.position,c=a.attributes.uv,h=a.attributes.uv1,d=a.attributes.normal,u=a.groups,f=a.drawRange;if(o!==null)if(Array.isArray(r))for(let g=0,b=u.length;g<b;g++){const m=u[g],p=r[m.materialIndex],x=Math.max(m.start,f.start),y=Math.min(o.count,Math.min(m.start+m.count,f.start+f.count));for(let v=x,S=y;v<S;v+=3){const T=o.getX(v),_=o.getX(v+1),M=o.getX(v+2);s=uo(this,p,e,n,c,h,d,T,_,M),s&&(s.faceIndex=Math.floor(v/3),s.face.materialIndex=m.materialIndex,t.push(s))}}else{const g=Math.max(0,f.start),b=Math.min(o.count,f.start+f.count);for(let m=g,p=b;m<p;m+=3){const x=o.getX(m),y=o.getX(m+1),v=o.getX(m+2);s=uo(this,r,e,n,c,h,d,x,y,v),s&&(s.faceIndex=Math.floor(m/3),t.push(s))}}else if(l!==void 0)if(Array.isArray(r))for(let g=0,b=u.length;g<b;g++){const m=u[g],p=r[m.materialIndex],x=Math.max(m.start,f.start),y=Math.min(l.count,Math.min(m.start+m.count,f.start+f.count));for(let v=x,S=y;v<S;v+=3){const T=v,_=v+1,M=v+2;s=uo(this,p,e,n,c,h,d,T,_,M),s&&(s.faceIndex=Math.floor(v/3),s.face.materialIndex=m.materialIndex,t.push(s))}}else{const g=Math.max(0,f.start),b=Math.min(l.count,f.start+f.count);for(let m=g,p=b;m<p;m+=3){const x=m,y=m+1,v=m+2;s=uo(this,r,e,n,c,h,d,x,y,v),s&&(s.faceIndex=Math.floor(m/3),t.push(s))}}}}function Tb(i,e,t,n,s,a,r,o){let l;if(e.side===fn?l=n.intersectTriangle(r,a,s,!0,o):l=n.intersectTriangle(s,a,r,e.side===ls,o),l===null)return null;ho.copy(o),ho.applyMatrix4(i.matrixWorld);const c=t.ray.origin.distanceTo(ho);return c<t.near||c>t.far?null:{distance:c,point:ho.clone(),object:i}}function uo(i,e,t,n,s,a,r,o,l,c){i.getVertexPosition(o,ro),i.getVertexPosition(l,oo),i.getVertexPosition(c,lo);const h=Tb(i,e,t,n,ro,oo,lo,Hu);if(h){const d=new N;Vn.getBarycoord(Hu,ro,oo,lo,d),s&&(h.uv=Vn.getInterpolatedAttribute(s,o,l,c,d,new Ee)),a&&(h.uv1=Vn.getInterpolatedAttribute(a,o,l,c,d,new Ee)),r&&(h.normal=Vn.getInterpolatedAttribute(r,o,l,c,d,new N),h.normal.dot(n.direction)>0&&h.normal.multiplyScalar(-1));const u={a:o,b:l,c,normal:new N,materialIndex:0};Vn.getNormal(ro,oo,lo,u.normal),h.face=u,h.barycoord=d}return h}const qa=new Tt,Vu=new Tt,Wu=new Tt,Eb=new Tt,qu=new Xe,fo=new N,hc=new wi,Xu=new Xe,dc=new Pa;class Es extends it{constructor(e,t){super(e,t),this.isSkinnedMesh=!0,this.type="SkinnedMesh",this.bindMode=_u,this.bindMatrix=new Xe,this.bindMatrixInverse=new Xe,this.boundingBox=null,this.boundingSphere=null}computeBoundingBox(){const e=this.geometry;this.boundingBox===null&&(this.boundingBox=new kn),this.boundingBox.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,fo),this.boundingBox.expandByPoint(fo)}computeBoundingSphere(){const e=this.geometry;this.boundingSphere===null&&(this.boundingSphere=new wi),this.boundingSphere.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,fo),this.boundingSphere.expandByPoint(fo)}copy(e,t){return super.copy(e,t),this.bindMode=e.bindMode,this.bindMatrix.copy(e.bindMatrix),this.bindMatrixInverse.copy(e.bindMatrixInverse),this.skeleton=e.skeleton,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}raycast(e,t){const n=this.material,s=this.matrixWorld;n!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),hc.copy(this.boundingSphere),hc.applyMatrix4(s),e.ray.intersectsSphere(hc)!==!1&&(Xu.copy(s).invert(),dc.copy(e.ray).applyMatrix4(Xu),!(this.boundingBox!==null&&dc.intersectsBox(this.boundingBox)===!1)&&this._computeIntersections(e,t,dc)))}getVertexPosition(e,t){return super.getVertexPosition(e,t),this.applyBoneTransform(e,t),t}bind(e,t){this.skeleton=e,t===void 0&&(this.updateMatrixWorld(!0),this.skeleton.calculateInverses(),t=this.matrixWorld),this.bindMatrix.copy(t),this.bindMatrixInverse.copy(t).invert()}pose(){this.skeleton.pose()}normalizeSkinWeights(){const e=new Tt,t=this.geometry.attributes.skinWeight;for(let n=0,s=t.count;n<s;n++){e.fromBufferAttribute(t,n);const a=1/e.manhattanLength();a!==1/0?e.multiplyScalar(a):e.set(1,0,0,0),t.setXYZW(n,e.x,e.y,e.z,e.w)}}updateMatrixWorld(e){super.updateMatrixWorld(e),this.bindMode===_u?this.bindMatrixInverse.copy(this.matrixWorld).invert():this.bindMode===w1?this.bindMatrixInverse.copy(this.bindMatrix).invert():Ne("SkinnedMesh: Unrecognized bindMode: "+this.bindMode)}applyBoneTransform(e,t){const n=this.skeleton,s=this.geometry;Vu.fromBufferAttribute(s.attributes.skinIndex,e),Wu.fromBufferAttribute(s.attributes.skinWeight,e),t.isVector4?(qa.copy(t),t.set(0,0,0,0)):(qa.set(t.x,t.y,t.z,1),t.set(0,0,0)),qa.applyMatrix4(this.bindMatrix);for(let a=0;a<4;a++){const r=Wu.getComponent(a);if(r!==0){const o=Vu.getComponent(a);qu.multiplyMatrices(n.bones[o].matrixWorld,n.boneInverses[o]),t.addScaledVector(Eb.copy(qa).applyMatrix4(qu),r)}}return t.isVector4&&(t.w=qa.w),t.applyMatrix4(this.bindMatrixInverse)}}class vm extends St{constructor(){super(),this.isBone=!0,this.type="Bone"}}class Os extends Bt{constructor(e=null,t=1,n=1,s,a,r,o,l,c=Ft,h=Ft,d,u){super(null,r,o,l,c,h,s,a,d,u),this.isDataTexture=!0,this.image={data:e,width:t,height:n},this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}}const ju=new Xe,Ab=new Xe;class xd{constructor(e=[],t=[]){this.uuid=Mi(),this.bones=e.slice(0),this.boneInverses=t,this.boneMatrices=null,this.previousBoneMatrices=null,this.boneTexture=null,this.previousBoneTexture=null,this.init()}init(){const e=this.bones,t=this.boneInverses;if(this.boneMatrices=new Float32Array(e.length*16),t.length===0)this.calculateInverses();else if(e.length!==t.length){Ne("Skeleton: Number of inverse bone matrices does not match amount of bones."),this.boneInverses=[];for(let n=0,s=this.bones.length;n<s;n++)this.boneInverses.push(new Xe)}}calculateInverses(){this.boneInverses.length=0;for(let e=0,t=this.bones.length;e<t;e++){const n=new Xe;this.bones[e]&&n.copy(this.bones[e].matrixWorld).invert(),this.boneInverses.push(n)}}pose(){for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&n.matrixWorld.copy(this.boneInverses[e]).invert()}for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&(n.parent&&n.parent.isBone?(n.matrix.copy(n.parent.matrixWorld).invert(),n.matrix.multiply(n.matrixWorld)):n.matrix.copy(n.matrixWorld),n.matrix.decompose(n.position,n.quaternion,n.scale))}}update(){const e=this.bones,t=this.boneInverses,n=this.boneMatrices,s=this.boneTexture;for(let a=0,r=e.length;a<r;a++){const o=e[a]?e[a].matrixWorld:Ab;ju.multiplyMatrices(o,t[a]),ju.toArray(n,a*16)}s!==null&&(s.needsUpdate=!0)}clone(){return new xd(this.bones,this.boneInverses)}computeBoneTexture(){let e=Math.sqrt(this.bones.length*4);e=Math.ceil(e/4)*4,e=Math.max(e,4);const t=new Float32Array(e*e*4);t.set(this.boneMatrices);const n=new Os(t,e,e,Xn,wn);return n.needsUpdate=!0,this.boneMatrices=t,this.boneTexture=n,this}getBoneByName(e){for(let t=0,n=this.bones.length;t<n;t++){const s=this.bones[t];if(s.name===e)return s}}dispose(){this.boneTexture!==null&&(this.boneTexture.dispose(),this.boneTexture=null),this.previousBoneTexture!==null&&(this.previousBoneTexture.dispose(),this.previousBoneTexture=null)}fromJSON(e,t){this.uuid=e.uuid;for(let n=0,s=e.bones.length;n<s;n++){const a=e.bones[n];let r=t[a];r===void 0&&(Ne("Skeleton: No bone found with UUID:",a),r=new vm),this.bones.push(r),this.boneInverses.push(new Xe().fromArray(e.boneInverses[n]))}return this.init(),this}toJSON(){const e={metadata:{version:4.7,type:"Skeleton",generator:"Skeleton.toJSON"},bones:[],boneInverses:[]};e.uuid=this.uuid;const t=this.bones,n=this.boneInverses;for(let s=0,a=t.length;s<a;s++){const r=t[s];e.bones.push(r.uuid);const o=n[s];e.boneInverses.push(o.toArray())}return e}}class rl extends Tn{constructor(e,t,n,s=1){super(e,t,n),this.isInstancedBufferAttribute=!0,this.meshPerAttribute=s}copy(e){return super.copy(e),this.meshPerAttribute=e.meshPerAttribute,this}toJSON(){const e=super.toJSON();return e.meshPerAttribute=this.meshPerAttribute,e.isInstancedBufferAttribute=!0,e}}const ta=new Xe,Ku=new Xe,po=[],$u=new kn,Rb=new Xe,Xa=new it,ja=new wi;class Cb extends it{constructor(e,t,n){super(e,t),this.isInstancedMesh=!0,this.instanceMatrix=new rl(new Float32Array(n*16),16),this.instanceColor=null,this.morphTexture=null,this.count=n,this.boundingBox=null,this.boundingSphere=null;for(let s=0;s<n;s++)this.setMatrixAt(s,Rb)}computeBoundingBox(){const e=this.geometry,t=this.count;this.boundingBox===null&&(this.boundingBox=new kn),e.boundingBox===null&&e.computeBoundingBox(),this.boundingBox.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,ta),$u.copy(e.boundingBox).applyMatrix4(ta),this.boundingBox.union($u)}computeBoundingSphere(){const e=this.geometry,t=this.count;this.boundingSphere===null&&(this.boundingSphere=new wi),e.boundingSphere===null&&e.computeBoundingSphere(),this.boundingSphere.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,ta),ja.copy(e.boundingSphere).applyMatrix4(ta),this.boundingSphere.union(ja)}copy(e,t){return super.copy(e,t),this.instanceMatrix.copy(e.instanceMatrix),this.morphTexture=e.morphTexture!==null?e.morphTexture.clone():null,this.instanceColor=e.instanceColor!==null?e.instanceColor.clone():null,this.count=e.count,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}getColorAt(e,t){return this.instanceColor===null?t.setRGB(1,1,1):t.fromArray(this.instanceColor.array,e*3)}getMatrixAt(e,t){return t.fromArray(this.instanceMatrix.array,e*16)}getMorphAt(e,t){const n=t.morphTargetInfluences,s=this.morphTexture.source.data.data,a=n.length+1,r=e*a+1;for(let o=0;o<n.length;o++)n[o]=s[r+o]}raycast(e,t){const n=this.matrixWorld,s=this.count;if(Xa.geometry=this.geometry,Xa.material=this.material,Xa.material!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),ja.copy(this.boundingSphere),ja.applyMatrix4(n),e.ray.intersectsSphere(ja)!==!1))for(let a=0;a<s;a++){this.getMatrixAt(a,ta),Ku.multiplyMatrices(n,ta),Xa.matrixWorld=Ku,Xa.raycast(e,po);for(let r=0,o=po.length;r<o;r++){const l=po[r];l.instanceId=a,l.object=this,t.push(l)}po.length=0}}setColorAt(e,t){return this.instanceColor===null&&(this.instanceColor=new rl(new Float32Array(this.instanceMatrix.count*3).fill(1),3)),t.toArray(this.instanceColor.array,e*3),this}setMatrixAt(e,t){return t.toArray(this.instanceMatrix.array,e*16),this}setMorphAt(e,t){const n=t.morphTargetInfluences,s=n.length+1;this.morphTexture===null&&(this.morphTexture=new Os(new Float32Array(s*this.count),s,this.count,cd,wn));const a=this.morphTexture.source.data.data;let r=0;for(let c=0;c<n.length;c++)r+=n[c];const o=this.geometry.morphTargetsRelative?1:1-r,l=s*e;return a[l]=o,a.set(n,l+1),this}updateMorphTargets(){}dispose(){super.dispose(),this.instanceMatrix.dispose(),this.instanceColor!==null&&this.instanceColor.dispose(),this.morphTexture!==null&&(this.morphTexture.dispose(),this.morphTexture=null)}}const xs=new wi,Pb=new Ee(.5,.5),mo=new N;class Lr{constructor(e=new Bi,t=new Bi,n=new Bi,s=new Bi,a=new Bi,r=new Bi){this.planes=[e,t,n,s,a,r]}set(e,t,n,s,a,r){const o=this.planes;return o[0].copy(e),o[1].copy(t),o[2].copy(n),o[3].copy(s),o[4].copy(a),o[5].copy(r),this}copy(e){const t=this.planes;for(let n=0;n<6;n++)t[n].copy(e.planes[n]);return this}setFromProjectionMatrix(e,t=ai,n=!1){const s=this.planes,a=e.elements,r=a[0],o=a[1],l=a[2],c=a[3],h=a[4],d=a[5],u=a[6],f=a[7],g=a[8],b=a[9],m=a[10],p=a[11],x=a[12],y=a[13],v=a[14],S=a[15];if(s[0].setComponents(c-r,f-h,p-g,S-x).normalize(),s[1].setComponents(c+r,f+h,p+g,S+x).normalize(),s[2].setComponents(c+o,f+d,p+b,S+y).normalize(),s[3].setComponents(c-o,f-d,p-b,S-y).normalize(),n)s[4].setComponents(l,u,m,v).normalize(),s[5].setComponents(c-l,f-u,p-m,S-v).normalize();else if(s[4].setComponents(c-l,f-u,p-m,S-v).normalize(),t===ai)s[5].setComponents(c+l,f+u,p+m,S+v).normalize();else if(t===Rr)s[5].setComponents(l,u,m,v).normalize();else throw new Error("THREE.Frustum.setFromProjectionMatrix(): Invalid coordinate system: "+t);return this}intersectsObject(e){if(e.boundingSphere!==void 0)e.boundingSphere===null&&e.computeBoundingSphere(),xs.copy(e.boundingSphere).applyMatrix4(e.matrixWorld);else{const t=e.geometry;t.boundingSphere===null&&t.computeBoundingSphere(),xs.copy(t.boundingSphere).applyMatrix4(e.matrixWorld)}return this.intersectsSphere(xs)}intersectsSprite(e){xs.center.set(0,0,0);const t=Pb.distanceTo(e.center);return xs.radius=.7071067811865476+t,xs.applyMatrix4(e.matrixWorld),this.intersectsSphere(xs)}intersectsSphere(e){const t=this.planes,n=e.center,s=-e.radius;for(let a=0;a<6;a++)if(t[a].distanceToPoint(n)<s)return!1;return!0}intersectsBox(e){const t=this.planes;for(let n=0;n<6;n++){const s=t[n];if(mo.x=s.normal.x>0?e.max.x:e.min.x,mo.y=s.normal.y>0?e.max.y:e.min.y,mo.z=s.normal.z>0?e.max.z:e.min.z,s.distanceToPoint(mo)<0)return!1}return!0}containsPoint(e){const t=this.planes;for(let n=0;n<6;n++)if(t[n].distanceToPoint(e)<0)return!1;return!0}clone(){return new this.constructor().copy(this)}}const Yu=new Xe;class yd{constructor(){this.coordinateSystem=ai,this._frustums=[],this._count=0}setFromArrayCamera(e){const t=e.cameras,n=this._frustums;for(let s=0;s<t.length;s++){const a=t[s];Yu.multiplyMatrices(a.projectionMatrix,a.matrixWorldInverse),n[s]===void 0&&(n[s]=new Lr),n[s].setFromProjectionMatrix(Yu,a.coordinateSystem,a.reversedDepth)}return this._count=t.length,this}getFrustum(e){return this._frustums[e]}intersectsObject(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsObject(e))return!0;return!1}intersectsSprite(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSprite(e))return!0;return!1}intersectsSphere(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSphere(e))return!0;return!1}intersectsBox(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsBox(e))return!0;return!1}containsPoint(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].containsPoint(e))return!0;return!1}copy(e){this.coordinateSystem=e.coordinateSystem;const t=this._frustums,n=e._frustums;for(let s=0;s<e._count;s++)t[s]===void 0&&(t[s]=new Lr),t[s].copy(n[s]);return this._count=e._count,this}clone(){return new yd().copy(this)}}class xm extends $n{constructor(e){super(),this.isLineBasicMaterial=!0,this.type="LineBasicMaterial",this.color=new Ie(16777215),this.map=null,this.linewidth=1,this.linecap="round",this.linejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.linewidth=e.linewidth,this.linecap=e.linecap,this.linejoin=e.linejoin,this.fog=e.fog,this}}const ol=new N,ll=new N,Ju=new Xe,Ka=new Pa,go=new wi,uc=new N,Zu=new N;class Sd extends St{constructor(e=new Yt,t=new xm){super(),this.isLine=!0,this.type="Line",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[0];for(let s=1,a=t.count;s<a;s++)ol.fromBufferAttribute(t,s-1),ll.fromBufferAttribute(t,s),n[s]=n[s-1],n[s]+=ol.distanceTo(ll);e.setAttribute("lineDistance",new xt(n,1))}else Ne("Line.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,a=e.params.Line.threshold,r=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),go.copy(n.boundingSphere),go.applyMatrix4(s),go.radius+=a,e.ray.intersectsSphere(go)===!1)return;Ju.copy(s).invert(),Ka.copy(e.ray).applyMatrix4(Ju);const o=a/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=this.isLineSegments?2:1,h=n.index,u=n.attributes.position;if(h!==null){const f=Math.max(0,r.start),g=Math.min(h.count,r.start+r.count);for(let b=f,m=g-1;b<m;b+=c){const p=h.getX(b),x=h.getX(b+1),y=bo(this,e,Ka,l,p,x,b);y&&t.push(y)}if(this.isLineLoop){const b=h.getX(g-1),m=h.getX(f),p=bo(this,e,Ka,l,b,m,g-1);p&&t.push(p)}}else{const f=Math.max(0,r.start),g=Math.min(u.count,r.start+r.count);for(let b=f,m=g-1;b<m;b+=c){const p=bo(this,e,Ka,l,b,b+1,b);p&&t.push(p)}if(this.isLineLoop){const b=bo(this,e,Ka,l,g-1,f,g-1);b&&t.push(b)}}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}}function bo(i,e,t,n,s,a,r){const o=i.geometry.attributes.position;if(ol.fromBufferAttribute(o,s),ll.fromBufferAttribute(o,a),t.distanceSqToSegment(ol,ll,uc,Zu)>n)return;uc.applyMatrix4(i.matrixWorld);const c=e.ray.origin.distanceTo(uc);if(!(c<e.near||c>e.far))return{distance:c,point:Zu.clone().applyMatrix4(i.matrixWorld),index:r,face:null,faceIndex:null,barycoord:null,object:i}}const Qu=new N,ef=new N;class Db extends Sd{constructor(e,t){super(e,t),this.isLineSegments=!0,this.type="LineSegments"}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[];for(let s=0,a=t.count;s<a;s+=2)Qu.fromBufferAttribute(t,s),ef.fromBufferAttribute(t,s+1),n[s]=s===0?0:n[s-1],n[s+1]=n[s]+Qu.distanceTo(ef);e.setAttribute("lineDistance",new xt(n,1))}else Ne("LineSegments.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}}class Lb extends Sd{constructor(e,t){super(e,t),this.isLineLoop=!0,this.type="LineLoop"}}class ym extends $n{constructor(e){super(),this.isPointsMaterial=!0,this.type="PointsMaterial",this.color=new Ie(16777215),this.map=null,this.alphaMap=null,this.size=1,this.sizeAttenuation=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.size=e.size,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}const tf=new Xe,Dh=new Pa,_o=new wi,vo=new N;class Sm extends St{constructor(e=new Yt,t=new ym){super(),this.isPoints=!0,this.type="Points",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,a=e.params.Points.threshold,r=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),_o.copy(n.boundingSphere),_o.applyMatrix4(s),_o.radius+=a,e.ray.intersectsSphere(_o)===!1)return;tf.copy(s).invert(),Dh.copy(e.ray).applyMatrix4(tf);const o=a/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=n.index,d=n.attributes.position;if(c!==null){const u=Math.max(0,r.start),f=Math.min(c.count,r.start+r.count);for(let g=u,b=f;g<b;g++){const m=c.getX(g);vo.fromBufferAttribute(d,m),nf(vo,m,l,s,e,t,this)}}else{const u=Math.max(0,r.start),f=Math.min(d.count,r.start+r.count);for(let g=u,b=f;g<b;g++)vo.fromBufferAttribute(d,g),nf(vo,g,l,s,e,t,this)}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}}function nf(i,e,t,n,s,a,r){const o=Dh.distanceSqToPoint(i);if(o<t){const l=new N;Dh.closestPointToPoint(i,l),l.applyMatrix4(n);const c=s.ray.origin.distanceTo(l);if(c<s.near||c>s.far)return;a.push({distance:c,distanceToRay:Math.sqrt(o),point:l,index:e,face:null,faceIndex:null,barycoord:null,object:r})}}class Mm extends Bt{constructor(e=[],t,n,s,a,r,o,l,c,h,d,u){super(null,r,o,l,c,h,s,a,d,u),this.isCompressedTexture=!0,this.image={width:t,height:n},this.mipmaps=e,this.flipY=!1,this.generateMipmaps=!1}}class LE extends Mm{constructor(e,t,n,s,a,r){super(e,t,n,a,r),this.isCompressedArrayTexture=!0,this.image.depth=s,this.wrapR=Un,this.layerUpdates=new Set}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}addLayerUpdate(e){this.layerUpdates.add(e)}clearLayerUpdates(){this.layerUpdates.clear()}}class IE extends Mm{constructor(e,t,n){super(void 0,e[0].width,e[0].height,t,n,Ns),this.isCompressedCubeTexture=!0,this.isCubeTexture=!0,this.image=e}}class wm extends Bt{constructor(e=[],t=Ns,n,s,a,r,o,l,c,h){super(e,t,n,s,a,r,o,l,c,h),this.isCubeTexture=!0,this.flipY=!1}get images(){return this.image}set images(e){this.image=e}}class ds extends Bt{constructor(e,t,n,s,a,r,o,l,c){super(e,t,n,s,a,r,o,l,c),this.isCanvasTexture=!0,this.needsUpdate=!0}}class ks extends Bt{constructor(e,t,n=Si,s,a,r,o=Ft,l=Ft,c,h=cs,d=1){if(h!==cs&&h!==Hi)throw new Error("THREE.DepthTexture: format must be either THREE.DepthFormat or THREE.DepthStencilFormat");const u={width:e,height:t,depth:d};super(u,s,a,r,o,l,h,n,c),this.isDepthTexture=!0,this.flipY=!1,this.generateMipmaps=!1,this.compareFunction=null}copy(e){return super.copy(e),this.source=new gd(Object.assign({},e.image)),this.compareFunction=e.compareFunction,this}toJSON(e){const t=super.toJSON(e);return t.compareFunction=this.compareFunction,t}}class Tm extends ks{constructor(e,t=Si,n=Ns,s,a,r=Ft,o=Ft,l,c=cs){const h={width:e,height:e,depth:1},d=[h,h,h,h,h,h];super(e,e,t,n,s,a,r,o,l,c),this.image=d,this.isCubeDepthTexture=!0,this.isCubeTexture=!0}get images(){return this.image}set images(e){this.image=e}}class Em extends Bt{constructor(e=null){super(),this.sourceTexture=e,this.isExternalTexture=!0}copy(e){return super.copy(e),this.sourceTexture=e.sourceTexture,this}}class ri extends Yt{constructor(e=1,t=1,n=1,s=1,a=1,r=1){super(),this.type="BoxGeometry",this.parameters={width:e,height:t,depth:n,widthSegments:s,heightSegments:a,depthSegments:r};const o=this;s=Math.floor(s),a=Math.floor(a),r=Math.floor(r);const l=[],c=[],h=[],d=[];let u=0,f=0;g("z","y","x",-1,-1,n,t,e,r,a,0),g("z","y","x",1,-1,n,t,-e,r,a,1),g("x","z","y",1,1,e,n,t,s,r,2),g("x","z","y",1,-1,e,n,-t,s,r,3),g("x","y","z",1,-1,e,t,n,s,a,4),g("x","y","z",-1,-1,e,t,-n,s,a,5),this.setIndex(l),this.setAttribute("position",new xt(c,3)),this.setAttribute("normal",new xt(h,3)),this.setAttribute("uv",new xt(d,2));function g(b,m,p,x,y,v,S,T,_,M,D){const A=v/_,R=S/M,L=v/2,F=S/2,C=T/2,k=_+1,z=M+1;let H=0,J=0;const G=new N;for(let j=0;j<z;j++){const ee=j*R-F;for(let he=0;he<k;he++){const re=he*A-L;G[b]=re*x,G[m]=ee*y,G[p]=C,c.push(G.x,G.y,G.z),G[b]=0,G[m]=0,G[p]=T>0?1:-1,h.push(G.x,G.y,G.z),d.push(he/_),d.push(1-j/M),H+=1}}for(let j=0;j<M;j++)for(let ee=0;ee<_;ee++){const he=u+ee+k*j,re=u+ee+k*(j+1),V=u+(ee+1)+k*(j+1),se=u+(ee+1)+k*j;l.push(he,re,se),l.push(re,V,se),J+=6}o.addGroup(f,J,D),f+=J,u+=H}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ri(e.width,e.height,e.depth,e.widthSegments,e.heightSegments,e.depthSegments)}}class Ir extends Yt{constructor(e=1,t=32,n=0,s=Math.PI*2){super(),this.type="CircleGeometry",this.parameters={radius:e,segments:t,thetaStart:n,thetaLength:s},t=Math.max(3,t);const a=[],r=[],o=[],l=[],c=new N,h=new Ee;r.push(0,0,0),o.push(0,0,1),l.push(.5,.5);for(let d=0,u=3;d<=t;d++,u+=3){const f=n+d/t*s;c.x=e*Math.cos(f),c.y=e*Math.sin(f),r.push(c.x,c.y,c.z),o.push(0,0,1),h.x=(r[u]/e+1)/2,h.y=(r[u+1]/e+1)/2,l.push(h.x,h.y)}for(let d=1;d<=t;d++)a.push(d,d+1,0);this.setIndex(a),this.setAttribute("position",new xt(r,3)),this.setAttribute("normal",new xt(o,3)),this.setAttribute("uv",new xt(l,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Ir(e.radius,e.segments,e.thetaStart,e.thetaLength)}}class wl extends Yt{constructor(e=1,t=1,n=1,s=32,a=1,r=!1,o=0,l=Math.PI*2){super(),this.type="CylinderGeometry",this.parameters={radiusTop:e,radiusBottom:t,height:n,radialSegments:s,heightSegments:a,openEnded:r,thetaStart:o,thetaLength:l};const c=this;s=Math.floor(s),a=Math.floor(a);const h=[],d=[],u=[],f=[];let g=0;const b=[],m=n/2;let p=0;x(),r===!1&&(e>0&&y(!0),t>0&&y(!1)),this.setIndex(h),this.setAttribute("position",new xt(d,3)),this.setAttribute("normal",new xt(u,3)),this.setAttribute("uv",new xt(f,2));function x(){const v=new N,S=new N;let T=0;const _=(t-e)/n;for(let M=0;M<=a;M++){const D=[],A=M/a,R=A*(t-e)+e;for(let L=0;L<=s;L++){const F=L/s,C=F*l+o,k=Math.sin(C),z=Math.cos(C);S.x=R*k,S.y=-A*n+m,S.z=R*z,d.push(S.x,S.y,S.z),v.set(k,_,z).normalize(),u.push(v.x,v.y,v.z),f.push(F,1-A),D.push(g++)}b.push(D)}for(let M=0;M<s;M++)for(let D=0;D<a;D++){const A=b[D][M],R=b[D+1][M],L=b[D+1][M+1],F=b[D][M+1];(e>0||D!==0)&&(h.push(A,R,F),T+=3),(t>0||D!==a-1)&&(h.push(R,L,F),T+=3)}c.addGroup(p,T,0),p+=T}function y(v){const S=g,T=new Ee,_=new N;let M=0;const D=v===!0?e:t,A=v===!0?1:-1;for(let L=1;L<=s;L++)d.push(0,m*A,0),u.push(0,A,0),f.push(.5,.5),g++;const R=g;for(let L=0;L<=s;L++){const C=L/s*l+o,k=Math.cos(C),z=Math.sin(C);_.x=D*z,_.y=m*A,_.z=D*k,d.push(_.x,_.y,_.z),u.push(0,A,0),T.x=k*.5+.5,T.y=z*.5*A+.5,f.push(T.x,T.y),g++}for(let L=0;L<s;L++){const F=S+L,C=R+L;v===!0?h.push(C,C+1,F):h.push(C+1,C,F),M+=3}c.addGroup(p,M,v===!0?1:2),p+=M}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new wl(e.radiusTop,e.radiusBottom,e.height,e.radialSegments,e.heightSegments,e.openEnded,e.thetaStart,e.thetaLength)}}class Yn extends Yt{constructor(e=1,t=1,n=1,s=1){super(),this.type="PlaneGeometry",this.parameters={width:e,height:t,widthSegments:n,heightSegments:s};const a=e/2,r=t/2,o=Math.floor(n),l=Math.floor(s),c=o+1,h=l+1,d=e/o,u=t/l,f=[],g=[],b=[],m=[];for(let p=0;p<h;p++){const x=p*u-r;for(let y=0;y<c;y++){const v=y*d-a;g.push(v,-x,0),b.push(0,0,1),m.push(y/o),m.push(1-p/l)}}for(let p=0;p<l;p++)for(let x=0;x<o;x++){const y=x+c*p,v=x+c*(p+1),S=x+1+c*(p+1),T=x+1+c*p;f.push(y,v,T),f.push(v,S,T)}this.setIndex(f),this.setAttribute("position",new xt(g,3)),this.setAttribute("normal",new xt(b,3)),this.setAttribute("uv",new xt(m,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Yn(e.width,e.height,e.widthSegments,e.heightSegments)}}class Tl extends Yt{constructor(e=.5,t=1,n=32,s=1,a=0,r=Math.PI*2){super(),this.type="RingGeometry",this.parameters={innerRadius:e,outerRadius:t,thetaSegments:n,phiSegments:s,thetaStart:a,thetaLength:r},n=Math.max(3,n),s=Math.max(1,s);const o=[],l=[],c=[],h=[];let d=e;const u=(t-e)/s,f=new N,g=new Ee;for(let b=0;b<=s;b++){for(let m=0;m<=n;m++){const p=a+m/n*r;f.x=d*Math.cos(p),f.y=d*Math.sin(p),l.push(f.x,f.y,f.z),c.push(0,0,1),g.x=(f.x/t+1)/2,g.y=(f.y/t+1)/2,h.push(g.x,g.y)}d+=u}for(let b=0;b<s;b++){const m=b*(n+1);for(let p=0;p<n;p++){const x=p+m,y=x,v=x+n+1,S=x+n+2,T=x+1;o.push(y,v,T),o.push(v,S,T)}}this.setIndex(o),this.setAttribute("position",new xt(l,3)),this.setAttribute("normal",new xt(c,3)),this.setAttribute("uv",new xt(h,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Tl(e.innerRadius,e.outerRadius,e.thetaSegments,e.phiSegments,e.thetaStart,e.thetaLength)}}class Md extends Yt{constructor(e=1,t=32,n=16,s=0,a=Math.PI*2,r=0,o=Math.PI){super(),this.type="SphereGeometry",this.parameters={radius:e,widthSegments:t,heightSegments:n,phiStart:s,phiLength:a,thetaStart:r,thetaLength:o},t=Math.max(3,Math.floor(t)),n=Math.max(2,Math.floor(n));const l=Math.min(r+o,Math.PI);let c=0;const h=[],d=new N,u=new N,f=[],g=[],b=[],m=[];for(let p=0;p<=n;p++){const x=[],y=p/n,v=r+y*o,S=e*Math.cos(v),T=Math.sqrt(e*e-S*S);let _=0;p===0&&r===0?_=.5/t:p===n&&l===Math.PI&&(_=-.5/t);for(let M=0;M<=t;M++){const D=M/t,A=s+D*a;d.x=-T*Math.cos(A),d.y=S,d.z=T*Math.sin(A),g.push(d.x,d.y,d.z),u.copy(d).normalize(),b.push(u.x,u.y,u.z),m.push(D+_,1-y),x.push(c++)}h.push(x)}for(let p=0;p<n;p++)for(let x=0;x<t;x++){const y=h[p][x+1],v=h[p][x],S=h[p+1][x],T=h[p+1][x+1];(p!==0||r>0)&&f.push(y,v,T),(p!==n-1||l<Math.PI)&&f.push(v,S,T)}this.setIndex(f),this.setAttribute("position",new xt(g,3)),this.setAttribute("normal",new xt(b,3)),this.setAttribute("uv",new xt(m,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Md(e.radius,e.widthSegments,e.heightSegments,e.phiStart,e.phiLength,e.thetaStart,e.thetaLength)}}class wd extends Yt{constructor(e=1,t=.4,n=12,s=48,a=Math.PI*2,r=0,o=Math.PI*2){super(),this.type="TorusGeometry",this.parameters={radius:e,tube:t,radialSegments:n,tubularSegments:s,arc:a,thetaStart:r,thetaLength:o},n=Math.floor(n),s=Math.floor(s);const l=[],c=[],h=[],d=[],u=new N,f=new N,g=new N;for(let b=0;b<=n;b++){const m=r+b/n*o;for(let p=0;p<=s;p++){const x=p/s*a;f.x=(e+t*Math.cos(m))*Math.cos(x),f.y=(e+t*Math.cos(m))*Math.sin(x),f.z=t*Math.sin(m),c.push(f.x,f.y,f.z),u.x=e*Math.cos(x),u.y=e*Math.sin(x),g.subVectors(f,u).normalize(),h.push(g.x,g.y,g.z),d.push(p/s),d.push(b/n)}}for(let b=1;b<=n;b++)for(let m=1;m<=s;m++){const p=(s+1)*b+m-1,x=(s+1)*(b-1)+m-1,y=(s+1)*(b-1)+m,v=(s+1)*b+m;l.push(p,x,v),l.push(x,y,v)}this.setIndex(l),this.setAttribute("position",new xt(c,3)),this.setAttribute("normal",new xt(h,3)),this.setAttribute("uv",new xt(d,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new wd(e.radius,e.tube,e.radialSegments,e.tubularSegments,e.arc,e.thetaStart,e.thetaLength)}}function Ea(i){const e={};for(const t in i){e[t]={};for(const n in i[t]){const s=i[t][n];if(sf(s))s.isRenderTargetTexture?(Ne("UniformsUtils: Textures of render targets cannot be cloned via cloneUniforms() or mergeUniforms()."),e[t][n]=null):e[t][n]=s.clone();else if(Array.isArray(s))if(sf(s[0])){const a=[];for(let r=0,o=s.length;r<o;r++)a[r]=s[r].clone();e[t][n]=a}else e[t][n]=s.slice();else e[t][n]=s}}return e}function gn(i){const e={};for(let t=0;t<i.length;t++){const n=Ea(i[t]);for(const s in n)e[s]=n[s]}return e}function sf(i){return i&&(i.isColor||i.isMatrix3||i.isMatrix4||i.isVector2||i.isVector3||i.isVector4||i.isTexture||i.isQuaternion)}function Ib(i){const e=[];for(let t=0;t<i.length;t++)e.push(i[t].clone());return e}function Am(i){const e=i.getRenderTarget();return e===null?i.outputColorSpace:e.isXRRenderTarget===!0?e.texture.colorSpace:st.workingColorSpace}const Gi={clone:Ea,merge:gn};var Nb=`void main() {
	gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
}`,Fb=`void main() {
	gl_FragColor = vec4( 1.0, 0.0, 0.0, 1.0 );
}`;class It extends $n{constructor(e){super(),this.isShaderMaterial=!0,this.type="ShaderMaterial",this.defines={},this.uniforms={},this.uniformsGroups=[],this.vertexShader=Nb,this.fragmentShader=Fb,this.linewidth=1,this.wireframe=!1,this.wireframeLinewidth=1,this.fog=!1,this.lights=!1,this.clipping=!1,this.forceSinglePass=!0,this.extensions={clipCullDistance:!1,multiDraw:!1},this.defaultAttributeValues={color:[1,1,1],uv:[0,0],uv1:[0,0]},this.index0AttributeName=void 0,this.uniformsNeedUpdate=!1,this.glslVersion=null,e!==void 0&&this.setValues(e)}copy(e){return super.copy(e),this.fragmentShader=e.fragmentShader,this.vertexShader=e.vertexShader,this.uniforms=Ea(e.uniforms),this.uniformsGroups=Ib(e.uniformsGroups),this.defines=Object.assign({},e.defines),this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.fog=e.fog,this.lights=e.lights,this.clipping=e.clipping,this.extensions=Object.assign({},e.extensions),this.glslVersion=e.glslVersion,this.defaultAttributeValues=Object.assign({},e.defaultAttributeValues),this.index0AttributeName=e.index0AttributeName,this.uniformsNeedUpdate=e.uniformsNeedUpdate,this}toJSON(e){const t=super.toJSON(e);t.glslVersion=this.glslVersion,t.uniforms={};for(const s in this.uniforms){const r=this.uniforms[s].value;r&&r.isTexture?t.uniforms[s]={type:"t",value:r.toJSON(e).uuid}:r&&r.isColor?t.uniforms[s]={type:"c",value:r.getHex()}:r&&r.isVector2?t.uniforms[s]={type:"v2",value:r.toArray()}:r&&r.isVector3?t.uniforms[s]={type:"v3",value:r.toArray()}:r&&r.isVector4?t.uniforms[s]={type:"v4",value:r.toArray()}:r&&r.isMatrix3?t.uniforms[s]={type:"m3",value:r.toArray()}:r&&r.isMatrix4?t.uniforms[s]={type:"m4",value:r.toArray()}:t.uniforms[s]={value:r}}Object.keys(this.defines).length>0&&(t.defines=this.defines),t.vertexShader=this.vertexShader,t.fragmentShader=this.fragmentShader,t.lights=this.lights,t.clipping=this.clipping;const n={};for(const s in this.extensions)this.extensions[s]===!0&&(n[s]=!0);return Object.keys(n).length>0&&(t.extensions=n),t}fromJSON(e,t){if(super.fromJSON(e,t),e.uniforms!==void 0)for(const n in e.uniforms){const s=e.uniforms[n];switch(this.uniforms[n]={},s.type){case"t":this.uniforms[n].value=t[s.value]||null;break;case"c":this.uniforms[n].value=new Ie().setHex(s.value);break;case"v2":this.uniforms[n].value=new Ee().fromArray(s.value);break;case"v3":this.uniforms[n].value=new N().fromArray(s.value);break;case"v4":this.uniforms[n].value=new Tt().fromArray(s.value);break;case"m3":this.uniforms[n].value=new Ye().fromArray(s.value);break;case"m4":this.uniforms[n].value=new Xe().fromArray(s.value);break;default:this.uniforms[n].value=s.value}}if(e.defines!==void 0&&(this.defines=e.defines),e.vertexShader!==void 0&&(this.vertexShader=e.vertexShader),e.fragmentShader!==void 0&&(this.fragmentShader=e.fragmentShader),e.glslVersion!==void 0&&(this.glslVersion=e.glslVersion),e.extensions!==void 0)for(const n in e.extensions)this.extensions[n]=e.extensions[n];return e.lights!==void 0&&(this.lights=e.lights),e.clipping!==void 0&&(this.clipping=e.clipping),this}}class Ub extends It{constructor(e){super(e),this.isRawShaderMaterial=!0,this.type="RawShaderMaterial"}}class un extends $n{constructor(e){super(),this.isMeshStandardMaterial=!0,this.type="MeshStandardMaterial",this.defines={STANDARD:""},this.color=new Ie(16777215),this.roughness=1,this.metalness=0,this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.emissive=new Ie(0),this.emissiveIntensity=1,this.emissiveMap=null,this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=il,this.normalScale=new Ee(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.roughnessMap=null,this.metalnessMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new hs,this.envMapIntensity=1,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.flatShading=!1,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.defines={STANDARD:""},this.color.copy(e.color),this.roughness=e.roughness,this.metalness=e.metalness,this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.emissive.copy(e.emissive),this.emissiveMap=e.emissiveMap,this.emissiveIntensity=e.emissiveIntensity,this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.roughnessMap=e.roughnessMap,this.metalnessMap=e.metalnessMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.envMapIntensity=e.envMapIntensity,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.flatShading=e.flatShading,this.fog=e.fog,this}}class vn extends un{constructor(e){super(),this.isMeshPhysicalMaterial=!0,this.defines={STANDARD:"",PHYSICAL:""},this.type="MeshPhysicalMaterial",this.anisotropyRotation=0,this.anisotropyMap=null,this.clearcoatMap=null,this.clearcoatRoughness=0,this.clearcoatRoughnessMap=null,this.clearcoatNormalScale=new Ee(1,1),this.clearcoatNormalMap=null,this.diffuseRoughnessMap=null,this.ior=1.5,Object.defineProperty(this,"reflectivity",{get:function(){return tt(2.5*(this.ior-1)/(this.ior+1),0,1)},set:function(t){this.ior=(1+.4*t)/(1-.4*t)}}),this.iridescenceMap=null,this.iridescenceIOR=1.3,this.iridescenceThicknessMinimum=100,this.iridescenceThicknessMaximum=400,this.iridescenceThicknessMap=null,this.sheenColor=new Ie(0),this.sheenColorMap=null,this.sheenRoughness=1,this.sheenRoughnessMap=null,this.transmissionMap=null,this.thickness=0,this.thicknessMap=null,this.attenuationDistance=1/0,this.attenuationColor=new Ie(1,1,1),this.specularIntensity=1,this.specularIntensityMap=null,this.specularColor=new Ie(1,1,1),this.specularColorMap=null,this._anisotropy=0,this._clearcoat=0,this._diffuseRoughness=0,this._dispersion=0,this._iridescence=0,this._retroreflectivity=0,this._sheen=0,this._transmission=0,this.setValues(e)}get anisotropy(){return this._anisotropy}set anisotropy(e){this._anisotropy>0!=e>0&&this.version++,this._anisotropy=e}get clearcoat(){return this._clearcoat}set clearcoat(e){this._clearcoat>0!=e>0&&this.version++,this._clearcoat=e}get diffuseRoughness(){return this._diffuseRoughness}set diffuseRoughness(e){this._diffuseRoughness>0!=e>0&&this.version++,this._diffuseRoughness=e}get iridescence(){return this._iridescence}set iridescence(e){this._iridescence>0!=e>0&&this.version++,this._iridescence=e}get dispersion(){return this._dispersion}set dispersion(e){this._dispersion>0!=e>0&&this.version++,this._dispersion=e}get retroreflectivity(){return this._retroreflectivity}set retroreflectivity(e){this._retroreflectivity>0!=e>0&&this.version++,this._retroreflectivity=e}get sheen(){return this._sheen}set sheen(e){this._sheen>0!=e>0&&this.version++,this._sheen=e}get transmission(){return this._transmission}set transmission(e){this._transmission>0!=e>0&&this.version++,this._transmission=e}get iridescenceThicknessRange(){return ma('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),[this.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum]}set iridescenceThicknessRange(e){ma('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),this.iridescenceThicknessMinimum=e[0],this.iridescenceThicknessMaximum=e[1]}copy(e){return super.copy(e),this.defines={STANDARD:"",PHYSICAL:""},this.anisotropy=e.anisotropy,this.anisotropyRotation=e.anisotropyRotation,this.anisotropyMap=e.anisotropyMap,this.clearcoat=e.clearcoat,this.clearcoatMap=e.clearcoatMap,this.clearcoatRoughness=e.clearcoatRoughness,this.clearcoatRoughnessMap=e.clearcoatRoughnessMap,this.clearcoatNormalMap=e.clearcoatNormalMap,this.clearcoatNormalScale.copy(e.clearcoatNormalScale),this.diffuseRoughness=e.diffuseRoughness,this.diffuseRoughnessMap=e.diffuseRoughnessMap,this.dispersion=e.dispersion,this.ior=e.ior,this.iridescence=e.iridescence,this.iridescenceMap=e.iridescenceMap,this.iridescenceIOR=e.iridescenceIOR,this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum,this.iridescenceThicknessMap=e.iridescenceThicknessMap,this.retroreflectivity=e.retroreflectivity,this.sheen=e.sheen,this.sheenColor.copy(e.sheenColor),this.sheenColorMap=e.sheenColorMap,this.sheenRoughness=e.sheenRoughness,this.sheenRoughnessMap=e.sheenRoughnessMap,this.transmission=e.transmission,this.transmissionMap=e.transmissionMap,this.thickness=e.thickness,this.thicknessMap=e.thicknessMap,this.attenuationDistance=e.attenuationDistance,this.attenuationColor.copy(e.attenuationColor),this.specularIntensity=e.specularIntensity,this.specularIntensityMap=e.specularIntensityMap,this.specularColor.copy(e.specularColor),this.specularColorMap=e.specularColorMap,this}}class Ob extends $n{constructor(e){super(),this.isMeshNormalMaterial=!0,this.type="MeshNormalMaterial",this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=il,this.normalScale=new Ee(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.flatShading=!1,this.setValues(e)}copy(e){return super.copy(e),this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.flatShading=e.flatShading,this}}class kb extends $n{constructor(e){super(),this.isMeshDepthMaterial=!0,this.type="MeshDepthMaterial",this.depthPacking=A1,this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.setValues(e)}copy(e){return super.copy(e),this.depthPacking=e.depthPacking,this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this}}class Bb extends $n{constructor(e){super(),this.isMeshDistanceMaterial=!0,this.type="MeshDistanceMaterial",this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.setValues(e)}copy(e){return super.copy(e),this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this}}function ss(i,e){return!i||i.constructor===e?i:typeof e.BYTES_PER_ELEMENT=="number"?new e(i):Array.prototype.slice.call(i)}function ar(i){return i!==void 0&&i.inTangents!==void 0&&i.outTangents!==void 0}function zb(i){function e(s,a){return i[s]-i[a]}const t=i.length,n=new Array(t);for(let s=0;s!==t;++s)n[s]=s;return n.sort(e),n}function af(i,e,t){const n=i.length,s=new i.constructor(n);for(let a=0,r=0;r!==n;++a){const o=t[a]*e;for(let l=0;l!==e;++l)s[r++]=i[o+l]}return s}function Gb(i,e,t,n){let s=1,a=i[0];for(;a!==void 0&&a[n]===void 0;)a=i[s++];if(a===void 0)return;let r=a[n];if(r!==void 0)if(Array.isArray(r))do r=a[n],r!==void 0&&(e.push(a.time),t.push(...r)),a=i[s++];while(a!==void 0);else if(r.toArray!==void 0)do r=a[n],r!==void 0&&(e.push(a.time),r.toArray(t,t.length)),a=i[s++];while(a!==void 0);else do r=a[n],r!==void 0&&(e.push(a.time),t.push(r)),a=i[s++];while(a!==void 0)}class Da{constructor(e,t,n,s){this.parameterPositions=e,this._cachedIndex=0,this.resultBuffer=s!==void 0?s:new t.constructor(n),this.sampleValues=t,this.valueSize=n,this.settings=null,this.DefaultSettings_={}}evaluate(e){const t=this.parameterPositions;let n=this._cachedIndex,s=t[n],a=t[n-1];n:{e:{let r;t:{i:if(!(e<s)){for(let o=n+2;;){if(s===void 0){if(e<a)break i;return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}if(n===o)break;if(a=s,s=t[++n],e<s)break e}r=t.length;break t}if(!(e>=a)){const o=t[1];e<o&&(n=2,a=o);for(let l=n-2;;){if(a===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(n===l)break;if(s=a,a=t[--n-1],e>=a)break e}r=n,n=0;break t}break n}for(;n<r;){const o=n+r>>>1;e<t[o]?r=o:n=o+1}if(s=t[n],a=t[n-1],a===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(s===void 0)return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}this._cachedIndex=n,this.intervalChanged_(n,a,s)}return this.interpolate_(n,a,e,s)}getSettings_(){return this.settings||this.DefaultSettings_}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,a=e*s;for(let r=0;r!==s;++r)t[r]=n[a+r];return t}interpolate_(){throw new Error("THREE.Interpolant: Call to abstract method.")}intervalChanged_(){}}class Hb extends Da{constructor(e,t,n,s){super(e,t,n,s),this._weightPrev=-0,this._offsetPrev=-0,this._weightNext=-0,this._offsetNext=-0,this.DefaultSettings_={endingStart:xu,endingEnd:xu}}intervalChanged_(e,t,n){const s=this.parameterPositions;let a=e-2,r=e+1,o=s[a],l=s[r];if(o===void 0)switch(this.getSettings_().endingStart){case yu:a=e,o=2*t-n;break;case Su:a=s.length-2,o=t+s[a]-s[a+1];break;default:a=e,o=n}if(l===void 0)switch(this.getSettings_().endingEnd){case yu:r=e,l=2*n-t;break;case Su:r=1,l=n+s[1]-s[0];break;default:r=e-1,l=t}const c=(n-t)*.5,h=this.valueSize;this._weightPrev=c/(t-o),this._weightNext=c/(l-n),this._offsetPrev=a*h,this._offsetNext=r*h}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this._offsetPrev,d=this._offsetNext,u=this._weightPrev,f=this._weightNext,g=(n-t)/(s-t),b=g*g,m=b*g,p=-u*m+2*u*b-u*g,x=(1+u)*m+(-1.5-2*u)*b+(-.5+u)*g+1,y=(-1-f)*m+(1.5+f)*b+.5*g,v=f*m-f*b;for(let S=0;S!==o;++S)a[S]=p*r[h+S]+x*r[c+S]+y*r[l+S]+v*r[d+S];return a}}class Vb extends Da{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=(n-t)/(s-t),d=1-h;for(let u=0;u!==o;++u)a[u]=r[c+u]*d+r[l+u]*h;return a}}class Wb extends Da{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e){return this.copySampleValue_(e-1)}}class qb extends Da{interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this.inTangents,d=this.outTangents;if(!h||!d){const g=(n-t)/(s-t),b=1-g;for(let m=0;m!==o;++m)a[m]=r[c+m]*b+r[l+m]*g;return a}const u=o*2,f=e-1;for(let g=0;g!==o;++g){const b=r[c+g],m=r[l+g],p=f*u+g*2,x=d[p],y=d[p+1],v=e*u+g*2,S=h[v],T=h[v+1],_=jb(n,t,x,S,s);a[g]=Rm(_,b,y,T,m)}return a}}function Rm(i,e,t,n,s){const a=1-i;return a*a*a*e+3*a*a*i*t+3*a*i*i*n+i*i*i*s}function Xb(i,e,t,n,s){const a=1-i;return 3*a*a*(t-e)+6*a*i*(n-t)+3*i*i*(s-n)}function jb(i,e,t,n,s){let a=(i-e)/(s-e);for(let r=0;r<8;r++){const o=Rm(a,e,t,n,s)-i;if(Math.abs(o)<1e-10)break;const l=Xb(a,e,t,n,s);if(Math.abs(l)<1e-10)break;a=Math.max(0,Math.min(1,a-o/l))}return a}class li{constructor(e,t,n,s){if(e===void 0)throw new Error("THREE.KeyframeTrack: track name is undefined");if(t===void 0||t.length===0)throw new Error("THREE.KeyframeTrack: no keyframes in track named "+e);this.name=e,this.times=ss(t,this.TimeBufferType),this.values=ss(n,this.ValueBufferType),this.setInterpolation(s||this.DefaultInterpolation)}static toJSON(e){const t=e.constructor;let n;if(t.toJSON!==this.toJSON)n=t.toJSON(e);else{n={name:e.name,times:ss(e.times,Array),values:ss(e.values,Array)};const s=e.getInterpolation();s!==e.DefaultInterpolation&&(n.interpolation=s),ar(e.settings)&&(n.settings={inTangents:ss(e.settings.inTangents,Array),outTangents:ss(e.settings.outTangents,Array)})}return n.type=e.ValueTypeName,n}InterpolantFactoryMethodDiscrete(e){return new Wb(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodLinear(e){return new Vb(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodSmooth(e){return new Hb(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodBezier(e){const t=new qb(this.times,this.values,this.getValueSize(),e);return this.settings&&(t.inTangents=this.settings.inTangents,t.outTangents=this.settings.outTangents),t}setInterpolation(e){let t;switch(e){case Er:t=this.InterpolantFactoryMethodDiscrete;break;case Ar:t=this.InterpolantFactoryMethodLinear;break;case Gl:t=this.InterpolantFactoryMethodSmooth;break;case vu:t=this.InterpolantFactoryMethodBezier;break}if(t===void 0){const n="unsupported interpolation for "+this.ValueTypeName+" keyframe track named "+this.name;if(this.createInterpolant===void 0)if(e!==this.DefaultInterpolation)this.setInterpolation(this.DefaultInterpolation);else throw new Error(n);return Ne("KeyframeTrack:",n),this}return this.createInterpolant=t,this}getInterpolation(){switch(this.createInterpolant){case this.InterpolantFactoryMethodDiscrete:return Er;case this.InterpolantFactoryMethodLinear:return Ar;case this.InterpolantFactoryMethodSmooth:return Gl;case this.InterpolantFactoryMethodBezier:return vu}}getValueSize(){return this.values.length/this.times.length}shift(e){if(e!==0){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]+=e;ar(this.settings)&&(rf(this.settings.inTangents,e),rf(this.settings.outTangents,e))}return this}scale(e){if(e!==1){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]*=e;ar(this.settings)&&(of(this.settings.inTangents,e),of(this.settings.outTangents,e))}return this}trim(e,t){const n=this.times,s=n.length;let a=0,r=s-1;for(;a!==s&&n[a]<e;)++a;for(;r!==-1&&n[r]>t;)--r;if(++r,a!==0||r!==s){a>=r&&(r=Math.max(r,1),a=r-1);const o=this.getValueSize();this.times=n.slice(a,r),this.values=this.values.slice(a*o,r*o)}return this}validate(){let e=!0;const t=this.getValueSize();t-Math.floor(t)!==0&&(We("KeyframeTrack: Invalid value size in track.",this),e=!1);const n=this.times,s=this.values,a=n.length;a===0&&(We("KeyframeTrack: Track is empty.",this),e=!1);let r=null;for(let o=0;o!==a;o++){const l=n[o];if(typeof l=="number"&&isNaN(l)){We("KeyframeTrack: Time is not a valid number.",this,o,l),e=!1;break}if(r!==null&&r>l){We("KeyframeTrack: Out of order keys.",this,o,l,r),e=!1;break}r=l}if(s!==void 0&&U1(s))for(let o=0,l=s.length;o!==l;++o){const c=s[o];if(isNaN(c)){We("KeyframeTrack: Value is not a valid number.",this,o,c),e=!1;break}}return e}optimize(){const e=this.times.slice(),t=this.values.slice(),n=this.getValueSize(),s=this.getInterpolation()===Gl,a=e.length-1;let r=1;for(let o=1;o<a;++o){let l=!1;const c=e[o],h=e[o+1];if(c!==h&&(o!==1||c!==e[0]))if(s)l=!0;else{const d=o*n,u=d-n,f=d+n;for(let g=0;g!==n;++g){const b=t[d+g];if(b!==t[u+g]||b!==t[f+g]){l=!0;break}}}if(l){if(o!==r){e[r]=e[o];const d=o*n,u=r*n;for(let f=0;f!==n;++f)t[u+f]=t[d+f]}++r}}if(a>0){e[r]=e[a];for(let o=a*n,l=r*n,c=0;c!==n;++c)t[l+c]=t[o+c];++r}return r!==e.length?(this.times=e.slice(0,r),this.values=t.slice(0,r*n)):(this.times=e,this.values=t),this}clone(){const e=this.times.slice(),t=this.values.slice(),n=this.constructor,s=new n(this.name,e,t);return s.createInterpolant=this.createInterpolant,ar(this.settings)&&(s.settings={inTangents:this.settings.inTangents.slice(),outTangents:this.settings.outTangents.slice()}),s}}function rf(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]+=e}function of(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]*=e}li.prototype.ValueTypeName="";li.prototype.TimeBufferType=Float32Array;li.prototype.ValueBufferType=Float32Array;li.prototype.DefaultInterpolation=Ar;class La extends li{constructor(e,t,n){super(e,t,n)}}La.prototype.ValueTypeName="bool";La.prototype.ValueBufferType=Array;La.prototype.DefaultInterpolation=Er;La.prototype.InterpolantFactoryMethodLinear=void 0;La.prototype.InterpolantFactoryMethodSmooth=void 0;class Cm extends li{constructor(e,t,n,s){super(e,t,n,s)}}Cm.prototype.ValueTypeName="color";class Nr extends li{constructor(e,t,n,s){super(e,t,n,s)}}Nr.prototype.ValueTypeName="number";class Kb extends Da{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=(n-t)/(s-t);let c=e*o;for(let h=c+o;c!==h;c+=4)Zn.slerpFlat(a,0,r,c-o,r,c,l);return a}}class Fr extends li{constructor(e,t,n,s){super(e,t,n,s)}InterpolantFactoryMethodLinear(e){return new Kb(this.times,this.values,this.getValueSize(),e)}}Fr.prototype.ValueTypeName="quaternion";Fr.prototype.InterpolantFactoryMethodSmooth=void 0;class Ia extends li{constructor(e,t,n){super(e,t,n)}}Ia.prototype.ValueTypeName="string";Ia.prototype.ValueBufferType=Array;Ia.prototype.DefaultInterpolation=Er;Ia.prototype.InterpolantFactoryMethodLinear=void 0;Ia.prototype.InterpolantFactoryMethodSmooth=void 0;class cl extends li{constructor(e,t,n,s){super(e,t,n,s)}}cl.prototype.ValueTypeName="vector";class $b{constructor(e="",t=-1,n=[],s=T1){this.name=e,this.tracks=n,this.duration=t,this.blendMode=s,this.uuid=Mi(),this.userData={},this.duration<0&&this.resetDuration()}static parse(e){const t=[],n=e.tracks,s=1/(e.fps||1);for(let r=0,o=n.length;r!==o;++r)t.push(Jb(n[r]).scale(s));const a=new this(e.name,e.duration,t,e.blendMode);return a.uuid=e.uuid,a.userData=JSON.parse(e.userData||"{}"),a}static toJSON(e){const t=[],n=e.tracks,s={name:e.name,duration:e.duration,tracks:t,uuid:e.uuid,blendMode:e.blendMode,userData:JSON.stringify(e.userData)};for(let a=0,r=n.length;a!==r;++a)t.push(li.toJSON(n[a]));return s}static CreateFromMorphTargetSequence(e,t,n,s){const a=t.length,r=[];for(let o=0;o<a;o++){let l=[],c=[];l.push((o+a-1)%a,o,(o+1)%a),c.push(0,1,0);const h=zb(l);l=af(l,1,h),c=af(c,1,h),!s&&l[0]===0&&(l.push(a),c.push(c[0])),r.push(new Nr(".morphTargetInfluences["+t[o].name+"]",l,c).scale(1/n))}return new this(e,-1,r)}static findByName(e,t){let n=e;if(!Array.isArray(e)){const s=e;n=s.geometry&&s.geometry.animations||s.animations}for(let s=0;s<n.length;s++)if(n[s].name===t)return n[s];return null}static CreateClipsFromMorphTargetSequences(e,t,n){const s={},a=/^([\w-]*?)([\d]+)$/;for(let o=0,l=e.length;o<l;o++){const c=e[o],h=c.name.match(a);if(h&&h.length>1){const d=h[1];let u=s[d];u||(s[d]=u=[]),u.push(c)}}const r=[];for(const o in s)r.push(this.CreateFromMorphTargetSequence(o,s[o],t,n));return r}resetDuration(){const e=this.tracks;let t=0;for(let n=0,s=e.length;n!==s;++n){const a=this.tracks[n];t=Math.max(t,a.times[a.times.length-1])}return this.duration=t,this}trim(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].trim(0,this.duration);return this}validate(){let e=!0;for(let t=0;t<this.tracks.length;t++)e=e&&this.tracks[t].validate();return e}optimize(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].optimize();return this}clone(){const e=[];for(let n=0;n<this.tracks.length;n++)e.push(this.tracks[n].clone());const t=new this.constructor(this.name,this.duration,e,this.blendMode);return t.userData=JSON.parse(JSON.stringify(this.userData)),t}toJSON(){return this.constructor.toJSON(this)}}function Yb(i){switch(i.toLowerCase()){case"scalar":case"double":case"float":case"number":case"integer":return Nr;case"vector":case"vector2":case"vector3":case"vector4":return cl;case"color":return Cm;case"quaternion":return Fr;case"bool":case"boolean":return La;case"string":return Ia}throw new Error("THREE.KeyframeTrack: Unsupported typeName: "+i)}function Jb(i){if(i.type===void 0)throw new Error("THREE.KeyframeTrack: track type undefined, can not parse");const e=Yb(i.type);if(i.times===void 0){const n=[],s=[];Gb(i.keys,n,s,"value"),i.times=n,i.values=s}let t;return e.parse!==void 0?t=e.parse(i):t=new e(i.name,i.times,i.values,i.interpolation),ar(i.settings)&&(t.settings={inTangents:ss(i.settings.inTangents,Float32Array),outTangents:ss(i.settings.outTangents,Float32Array)}),t}const Vi={enabled:!1,files:{},add:function(i,e){this.enabled!==!1&&(lf(i)||(this.files[i]=e))},get:function(i){if(this.enabled!==!1&&!lf(i))return this.files[i]},remove:function(i){delete this.files[i]},clear:function(){this.files={}}};function lf(i){try{const e=i.slice(i.indexOf(":")+1);return new URL(e).protocol==="blob:"}catch{return!1}}class Zb{constructor(e,t,n){const s=this;let a=!1,r=0,o=0,l;const c=[];this.onStart=void 0,this.onLoad=e,this.onProgress=t,this.onError=n,this._abortController=null,this.itemStart=function(h){o++,a===!1&&s.onStart!==void 0&&s.onStart(h,r,o),a=!0},this.itemEnd=function(h){r++,s.onProgress!==void 0&&s.onProgress(h,r,o),r===o&&(a=!1,s.onLoad!==void 0&&s.onLoad())},this.itemError=function(h){s.onError!==void 0&&s.onError(h)},this.resolveURL=function(h){return h=h.normalize("NFC"),l?l(h):h},this.setURLModifier=function(h){return l=h,this},this.addHandler=function(h,d){return c.push(h,d),this},this.removeHandler=function(h){const d=c.indexOf(h);return d!==-1&&c.splice(d,2),this},this.getHandler=function(h){for(let d=0,u=c.length;d<u;d+=2){const f=c[d],g=c[d+1];if(f.global&&(f.lastIndex=0),f.test(h))return g}return null},this.abort=function(){return this.abortController.abort(),this._abortController=null,this}}get abortController(){return this._abortController||(this._abortController=new AbortController),this._abortController}}const Qb=new Zb;class Bs{constructor(e){this.manager=e!==void 0?e:Qb,this.crossOrigin="anonymous",this.withCredentials=!1,this.path="",this.resourcePath="",this.requestHeader={},this.priority="auto",this.cache="default",typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}load(){}loadAsync(e,t){const n=this;return new Promise(function(s,a){n.load(e,s,t,a)})}parse(){}setCrossOrigin(e){return this.crossOrigin=e,this}setWithCredentials(e){return this.withCredentials=e,this}setPath(e){return this.path=e,this}setResourcePath(e){return this.resourcePath=e,this}setRequestHeader(e){return this.requestHeader=e,this}setPriority(e){return this.priority=e,this}setCache(e){return this.cache=e,this}abort(){return this}}Bs.DEFAULT_MATERIAL_NAME="__DEFAULT";const Li={};class e_ extends Error{constructor(e,t){super(e),this.response=t}}class Td extends Bs{constructor(e){super(e),this.mimeType="",this.responseType="",this._abortController=new AbortController}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=Vi.get(`file:${e}`);if(a!==void 0){this.manager.itemStart(e),setTimeout(()=>{t&&t(a),this.manager.itemEnd(e)},0);return}if(Li[e]!==void 0){Li[e].push({onLoad:t,onProgress:n,onError:s});return}Li[e]=[],Li[e].push({onLoad:t,onProgress:n,onError:s});const r=new Request(e,{headers:new Headers(this.requestHeader),credentials:this.withCredentials?"include":"same-origin",priority:this.priority,cache:this.cache,signal:typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal}),o=this.mimeType,l=this.responseType;fetch(r).then(c=>{if(c.status===200||c.status===0){if(c.status===0&&Ne("FileLoader: HTTP Status 0 received."),typeof ReadableStream>"u"||c.body===void 0||c.body.getReader===void 0)return c;const h=Li[e],d=c.body.getReader(),u=c.headers.get("X-File-Size")||c.headers.get("Content-Length"),f=u?parseInt(u):0,g=f!==0;let b=0;const m=new ReadableStream({start(p){x();function x(){d.read().then(({done:y,value:v})=>{if(y)p.close();else{b+=v.byteLength;const S=new ProgressEvent("progress",{lengthComputable:g,loaded:b,total:f});for(let T=0,_=h.length;T<_;T++){const M=h[T];M.onProgress&&M.onProgress(S)}p.enqueue(v),x()}},y=>{p.error(y)})}}});return new Response(m)}else throw new e_(`fetch for "${c.url}" responded with ${c.status}: ${c.statusText}`,c)}).then(c=>{switch(l){case"arraybuffer":return c.arrayBuffer();case"blob":return c.blob();case"document":return c.text().then(h=>new DOMParser().parseFromString(h,o));case"json":return c.json();default:if(o==="")return c.text();{const d=/charset="?([^;"\s]*)"?/i.exec(o),u=d&&d[1]?d[1].toLowerCase():void 0,f=new TextDecoder(u);return c.arrayBuffer().then(g=>f.decode(g))}}}).then(c=>{Vi.add(`file:${e}`,c);const h=Li[e];delete Li[e];for(let d=0,u=h.length;d<u;d++){const f=h[d];f.onLoad&&f.onLoad(c)}}).catch(c=>{const h=Li[e];if(h===void 0)throw this.manager.itemError(e),c;delete Li[e];for(let d=0,u=h.length;d<u;d++){const f=h[d];f.onError&&f.onError(c)}this.manager.itemError(e)}).finally(()=>{this.manager.itemEnd(e)}),this.manager.itemStart(e)}setResponseType(e){return this.responseType=e,this}setMimeType(e){return this.mimeType=e,this}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const na=new WeakMap;class t_ extends Bs{constructor(e){super(e)}load(e,t,n,s){this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=this,r=Vi.get(`image:${e}`);if(r!==void 0){if(r.complete===!0)a.manager.itemStart(e),setTimeout(function(){t&&t(r),a.manager.itemEnd(e)},0);else{let d=na.get(r);d===void 0&&(d=[],na.set(r,d)),d.push({onLoad:t,onError:s})}return r}const o=Cr("img");function l(){h(),t&&t(this);const d=na.get(this)||[];for(let u=0;u<d.length;u++){const f=d[u];f.onLoad&&f.onLoad(this)}na.delete(this),a.manager.itemEnd(e)}function c(d){h(),s&&s(d),Vi.remove(`image:${e}`);const u=na.get(this)||[];for(let f=0;f<u.length;f++){const g=u[f];g.onError&&g.onError(d)}na.delete(this),a.manager.itemError(e),a.manager.itemEnd(e)}function h(){o.removeEventListener("load",l,!1),o.removeEventListener("error",c,!1)}return o.addEventListener("load",l,!1),o.addEventListener("error",c,!1),e.slice(0,5)!=="data:"&&this.crossOrigin!==void 0&&(o.crossOrigin=this.crossOrigin),Vi.add(`image:${e}`,o),a.manager.itemStart(e),o.fetchPriority=this.priority,o.src=e,o}}class n_ extends Bs{constructor(e){super(e)}load(e,t,n,s){const a=this,r=new Os,o=new Td(this.manager);return o.setPriority(this.priority),o.setCache(this.cache),o.setResponseType("arraybuffer"),o.setRequestHeader(this.requestHeader),o.setPath(this.path),o.setWithCredentials(a.withCredentials),o.load(e,function(l){let c;try{c=a.parse(l)}catch(h){s!==void 0?s(h):We(h);return}a._applyTexData(r,c),t&&t(r,c)},n,s),r}createDataTexture(e){const t=new Os;return this._applyTexData(t,this.parse(e)),t}_applyTexData(e,t){t.image!==void 0?e.image=t.image:t.data!==void 0&&(e.image.width=t.width,e.image.height=t.height,e.image.data=t.data),e.wrapS=t.wrapS!==void 0?t.wrapS:Un,e.wrapT=t.wrapT!==void 0?t.wrapT:Un,e.magFilter=t.magFilter!==void 0?t.magFilter:Nt,e.minFilter=t.minFilter!==void 0?t.minFilter:Nt,e.anisotropy=t.anisotropy!==void 0?t.anisotropy:1,t.colorSpace!==void 0&&(e.colorSpace=t.colorSpace),t.flipY!==void 0&&(e.flipY=t.flipY),t.format!==void 0&&(e.format=t.format),t.type!==void 0&&(e.type=t.type),t.mipmaps!==void 0&&(e.mipmaps=t.mipmaps,e.minFilter=si),t.mipmapCount===1&&(e.minFilter=Nt),t.generateMipmaps!==void 0&&(e.generateMipmaps=t.generateMipmaps),e.needsUpdate=!0}}class i_ extends Bs{constructor(e){super(e)}load(e,t,n,s){const a=new Bt,r=new t_(this.manager);return r.setPriority(this.priority),r.setCache(this.cache),r.setCrossOrigin(this.crossOrigin),r.setPath(this.path),r.load(e,function(o){a.image=o,a.needsUpdate=!0,t!==void 0&&t(a)},n,s),a}}class El extends St{static registerNode(e){this.prototype._lightNode=e}constructor(e,t=1){super(),this.isLight=!0,this.type="Light",this.color=new Ie(e),this.intensity=t}copy(e,t){return super.copy(e,t),this.color.copy(e.color),this.intensity=e.intensity,this}toJSON(e){const t=super.toJSON(e);return t.object.color=this.color.getHex(),t.object.intensity=this.intensity,t}}class Pm extends El{constructor(e,t,n){super(e,n),this.isHemisphereLight=!0,this.type="HemisphereLight",this.position.copy(St.DEFAULT_UP),this.updateMatrix(),this.groundColor=new Ie(t)}copy(e,t){return super.copy(e,t),this.groundColor.copy(e.groundColor),this}toJSON(e){const t=super.toJSON(e);return t.object.groundColor=this.groundColor.getHex(),t}}const fc=new Xe,cf=new N,hf=new N;class Ed{constructor(e){this.camera=e,this.intensity=1,this.bias=0,this.biasNode=null,this.normalBias=0,this.radius=1,this.blurSamples=8,this.mapSize=new Ee(512,512),this.mapType=Mn,this.map=null,this.mapPass=null,this.matrix=new Xe,this.autoUpdate=!0,this.needsUpdate=!1,this._frustum=new Lr,this._frameExtents=new Ee(1,1),this._viewportCount=1,this._viewports=[new Tt(0,0,1,1)]}getViewportCount(){return this._viewportCount}getCamera(){return this.camera}getFrustum(){return this._frustum}updateMatrices(e){const t=this.camera;cf.setFromMatrixPosition(e.matrixWorld),t.position.copy(cf),hf.setFromMatrixPosition(e.target.matrixWorld),t.lookAt(hf),t.updateMatrixWorld(),this._updateMatrix(t,this.matrix,this._frustum)}_updateMatrix(e,t,n,s){fc.multiplyMatrices(e.projectionMatrix,e.matrixWorldInverse),n.setFromProjectionMatrix(fc,e.coordinateSystem,e.reversedDepth);const a=this._frameExtents,r=s?s.z/a.x:1,o=s?s.w/a.y:1,l=s?s.x/a.x:0,c=s?s.y/a.y:0;e.coordinateSystem===Rr||e.reversedDepth?t.set(.5*r,0,0,.5*r+l,0,.5*o,0,.5*o+c,0,0,1,0,0,0,0,1):t.set(.5*r,0,0,.5*r+l,0,.5*o,0,.5*o+c,0,0,.5,.5,0,0,0,1),t.multiply(fc)}getViewport(e){return this._viewports[e]}getFrameExtents(){return this._frameExtents}dispose(){this.map&&this.map.dispose(),this.mapPass&&this.mapPass.dispose()}copy(e){return this.camera=e.camera.clone(),this.intensity=e.intensity,this.bias=e.bias,this.radius=e.radius,this.autoUpdate=e.autoUpdate,this.needsUpdate=e.needsUpdate,this.normalBias=e.normalBias,this.blurSamples=e.blurSamples,this.mapSize.copy(e.mapSize),this.mapType=e.mapType,this.biasNode=e.biasNode,this}clone(){return new this.constructor().copy(this)}toJSON(){const e={};return e.intensity=this.intensity,e.bias=this.bias,e.normalBias=this.normalBias,e.radius=this.radius,e.blurSamples=this.blurSamples,e.mapSize=this.mapSize.toArray(),e.mapType=this.mapType,e.camera=this.camera.toJSON(!1).object,delete e.camera.matrix,e}}const xo=new N,yo=new Zn,ci=new N;class Dm extends St{constructor(){super(),this.isCamera=!0,this.type="Camera",this.matrixWorldInverse=new Xe,this.projectionMatrix=new Xe,this.projectionMatrixInverse=new Xe,this.coordinateSystem=ai,this._reversedDepth=!1}get reversedDepth(){return this._reversedDepth}copy(e,t){return super.copy(e,t),this.matrixWorldInverse.copy(e.matrixWorldInverse),this.projectionMatrix.copy(e.projectionMatrix),this.projectionMatrixInverse.copy(e.projectionMatrixInverse),this.coordinateSystem=e.coordinateSystem,this}getWorldDirection(e){return super.getWorldDirection(e).negate()}updateMatrixWorld(e){super.updateMatrixWorld(e),this.matrixWorld.decompose(xo,yo,ci),ci.x===1&&ci.y===1&&ci.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(xo,yo,ci.set(1,1,1)).invert()}updateWorldMatrix(e,t,n=!1){super.updateWorldMatrix(e,t,n),this.matrixWorld.decompose(xo,yo,ci),ci.x===1&&ci.y===1&&ci.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(xo,yo,ci.set(1,1,1)).invert()}clone(){return new this.constructor().copy(this)}}const Qi=new N,df=new Ee,uf=new Ee;class Sn extends Dm{constructor(e=50,t=1,n=.1,s=2e3){super(),this.isPerspectiveCamera=!0,this.type="PerspectiveCamera",this.fov=e,this.zoom=1,this.near=n,this.far=s,this.focus=10,this.aspect=t,this.view=null,this.filmGauge=35,this.filmOffset=0,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.fov=e.fov,this.zoom=e.zoom,this.near=e.near,this.far=e.far,this.focus=e.focus,this.aspect=e.aspect,this.view=e.view===null?null:Object.assign({},e.view),this.filmGauge=e.filmGauge,this.filmOffset=e.filmOffset,this}setFocalLength(e){const t=.5*this.getFilmHeight()/e;this.fov=Ta*2*Math.atan(t),this.updateProjectionMatrix()}getFocalLength(){const e=Math.tan(pr*.5*this.fov);return .5*this.getFilmHeight()/e}getEffectiveFOV(){return Ta*2*Math.atan(Math.tan(pr*.5*this.fov)/this.zoom)}getFilmWidth(){return this.filmGauge*Math.min(this.aspect,1)}getFilmHeight(){return this.filmGauge/Math.max(this.aspect,1)}getViewBounds(e,t,n){Qi.set(-1,-1,.5).applyMatrix4(this.projectionMatrixInverse),t.set(Qi.x,Qi.y).multiplyScalar(-e/Qi.z),Qi.set(1,1,.5).applyMatrix4(this.projectionMatrixInverse),n.set(Qi.x,Qi.y).multiplyScalar(-e/Qi.z)}getViewSize(e,t){return this.getViewBounds(e,df,uf),t.subVectors(uf,df)}setViewOffset(e,t,n,s,a,r){this.aspect=e/t,this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=a,this.view.height=r,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=this.near;let t=e*Math.tan(pr*.5*this.fov)/this.zoom,n=2*t,s=this.aspect*n,a=-.5*s;const r=this.view;if(this.view!==null&&this.view.enabled){const l=r.fullWidth,c=r.fullHeight;a+=r.offsetX*s/l,t-=r.offsetY*n/c,s*=r.width/l,n*=r.height/c}const o=this.filmOffset;o!==0&&(a+=e*o/this.getFilmWidth()),this.projectionMatrix.makePerspective(a,a+s,t,t-n,e,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.fov=this.fov,t.object.zoom=this.zoom,t.object.near=this.near,t.object.far=this.far,t.object.focus=this.focus,t.object.aspect=this.aspect,this.view!==null&&(t.object.view=Object.assign({},this.view)),t.object.filmGauge=this.filmGauge,t.object.filmOffset=this.filmOffset,t}}class s_ extends Ed{constructor(){super(new Sn(50,1,.5,500)),this.isSpotLightShadow=!0,this.focus=1,this.aspect=1}updateMatrices(e){const t=this.camera,n=Ta*2*e.angle*this.focus,s=this.mapSize.width/this.mapSize.height*this.aspect,a=e.distance||t.far;(n!==t.fov||s!==t.aspect||a!==t.far)&&(t.fov=n,t.aspect=s,t.far=a,t.updateProjectionMatrix()),super.updateMatrices(e)}copy(e){return super.copy(e),this.focus=e.focus,this.aspect=e.aspect,this}toJSON(){const e=super.toJSON();return e.focus=this.focus,e.aspect=this.aspect,e}}class Ad extends El{constructor(e,t,n=0,s=Math.PI/3,a=0,r=2){super(e,t),this.isSpotLight=!0,this.type="SpotLight",this.position.copy(St.DEFAULT_UP),this.updateMatrix(),this.target=new St,this.distance=n,this.angle=s,this.penumbra=a,this.decay=r,this.map=null,this.shadow=new s_}get power(){return this.intensity*Math.PI}set power(e){this.intensity=e/Math.PI}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.angle=e.angle,this.penumbra=e.penumbra,this.decay=e.decay,this.target=e.target.clone(),this.map=e.map,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.angle=this.angle,t.object.decay=this.decay,t.object.penumbra=this.penumbra,t.object.target=this.target.uuid,this.map&&this.map.isTexture&&(t.object.map=this.map.toJSON(e).uuid),t.object.shadow=this.shadow.toJSON(),t}}class a_ extends Ed{constructor(){super(new Sn(90,1,.5,500)),this.isPointLightShadow=!0}}class Lm extends El{constructor(e,t,n=0,s=2){super(e,t),this.isPointLight=!0,this.type="PointLight",this.distance=n,this.decay=s,this.shadow=new a_}get power(){return this.intensity*4*Math.PI}set power(e){this.intensity=e/(4*Math.PI)}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.decay=e.decay,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.decay=this.decay,t.object.shadow=this.shadow.toJSON(),t}}class Al extends Dm{constructor(e=-1,t=1,n=1,s=-1,a=.1,r=2e3){super(),this.isOrthographicCamera=!0,this.type="OrthographicCamera",this.zoom=1,this.view=null,this.left=e,this.right=t,this.top=n,this.bottom=s,this.near=a,this.far=r,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.left=e.left,this.right=e.right,this.top=e.top,this.bottom=e.bottom,this.near=e.near,this.far=e.far,this.zoom=e.zoom,this.view=e.view===null?null:Object.assign({},e.view),this}setViewOffset(e,t,n,s,a,r){this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=a,this.view.height=r,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=(this.right-this.left)/(2*this.zoom),t=(this.top-this.bottom)/(2*this.zoom),n=(this.right+this.left)/2,s=(this.top+this.bottom)/2;let a=n-e,r=n+e,o=s+t,l=s-t;if(this.view!==null&&this.view.enabled){const c=(this.right-this.left)/this.view.fullWidth/this.zoom,h=(this.top-this.bottom)/this.view.fullHeight/this.zoom;a+=c*this.view.offsetX,r=a+c*this.view.width,o-=h*this.view.offsetY,l=o-h*this.view.height}this.projectionMatrix.makeOrthographic(a,r,o,l,this.near,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.zoom=this.zoom,t.object.left=this.left,t.object.right=this.right,t.object.top=this.top,t.object.bottom=this.bottom,t.object.near=this.near,t.object.far=this.far,this.view!==null&&(t.object.view=Object.assign({},this.view)),t}}class r_ extends Ed{constructor(){super(new Al(-5,5,5,-5,.5,500)),this.isDirectionalLightShadow=!0}}class Lh extends El{constructor(e,t){super(e,t),this.isDirectionalLight=!0,this.type="DirectionalLight",this.position.copy(St.DEFAULT_UP),this.updateMatrix(),this.target=new St,this.shadow=new r_}dispose(){super.dispose(),this.shadow.dispose()}copy(e){return super.copy(e),this.target=e.target.clone(),this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.shadow=this.shadow.toJSON(),t.object.target=this.target.uuid,t}}class gr{static extractUrlBase(e){const t=e.lastIndexOf("/");return t===-1?"./":e.slice(0,t+1)}static resolveURL(e,t){return typeof e!="string"||e===""?"":(/^https?:\/\//i.test(t)&&/^\//.test(e)&&(t=t.replace(/(^https?:\/\/[^\/]+).*/i,"$1")),/^(https?:)?\/\//i.test(e)||/^data:.*,.*$/i.test(e)||/^blob:.*$/i.test(e)?e:t+e)}}const pc=new WeakMap;class o_ extends Bs{constructor(e){super(e),this.isImageBitmapLoader=!0,typeof createImageBitmap>"u"&&Ne("ImageBitmapLoader: createImageBitmap() not supported."),typeof fetch>"u"&&Ne("ImageBitmapLoader: fetch() not supported."),this.options={premultiplyAlpha:"none"},this._abortController=new AbortController}setOptions(e){return this.options=e,this}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=this,r=Vi.get(`image-bitmap:${e}`);if(r!==void 0){if(a.manager.itemStart(e),r.then){r.then(c=>{pc.has(r)===!0?(s&&s(pc.get(r)),a.manager.itemError(e),a.manager.itemEnd(e)):(t&&t(c),a.manager.itemEnd(e))});return}setTimeout(function(){t&&t(r),a.manager.itemEnd(e)},0);return}const o={};o.credentials=this.withCredentials||this.crossOrigin!=="anonymous"?"include":"same-origin",o.headers=this.requestHeader,o.priority=this.priority,o.cache=this.cache,o.signal=typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal;const l=fetch(e,o).then(function(c){return c.blob()}).then(function(c){return createImageBitmap(c,Object.assign({},a.options,{colorSpaceConversion:"none"}))}).then(function(c){return Vi.add(`image-bitmap:${e}`,c),t&&t(c),a.manager.itemEnd(e),c}).catch(function(c){s&&s(c),pc.set(l,c),Vi.remove(`image-bitmap:${e}`),a.manager.itemError(e),a.manager.itemEnd(e)});Vi.add(`image-bitmap:${e}`,l),a.manager.itemStart(e)}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const ia=-90,sa=1;class Ih extends St{constructor(e,t,n){super(),this.type="CubeCamera",this.renderTarget=n,this.coordinateSystem=null,this.activeMipmapLevel=0;const s=new Sn(ia,sa,e,t);s.layers=this.layers,this.add(s);const a=new Sn(ia,sa,e,t);a.layers=this.layers,this.add(a);const r=new Sn(ia,sa,e,t);r.layers=this.layers,this.add(r);const o=new Sn(ia,sa,e,t);o.layers=this.layers,this.add(o);const l=new Sn(ia,sa,e,t);l.layers=this.layers,this.add(l);const c=new Sn(ia,sa,e,t);c.layers=this.layers,this.add(c)}updateCoordinateSystem(){const e=this.coordinateSystem,t=this.children.concat(),[n,s,a,r,o,l]=t;for(const c of t)this.remove(c);if(e===ai)n.up.set(0,1,0),n.lookAt(1,0,0),s.up.set(0,1,0),s.lookAt(-1,0,0),a.up.set(0,0,-1),a.lookAt(0,1,0),r.up.set(0,0,1),r.lookAt(0,-1,0),o.up.set(0,1,0),o.lookAt(0,0,1),l.up.set(0,1,0),l.lookAt(0,0,-1);else if(e===Rr)n.up.set(0,-1,0),n.lookAt(-1,0,0),s.up.set(0,-1,0),s.lookAt(1,0,0),a.up.set(0,0,1),a.lookAt(0,1,0),r.up.set(0,0,-1),r.lookAt(0,-1,0),o.up.set(0,-1,0),o.lookAt(0,0,1),l.up.set(0,-1,0),l.lookAt(0,0,-1);else throw new Error("THREE.CubeCamera.updateCoordinateSystem(): Invalid coordinate system: "+e);for(const c of t)this.add(c),c.updateMatrixWorld()}update(e,t){this.parent===null&&this.updateMatrixWorld();const{renderTarget:n,activeMipmapLevel:s}=this;this.coordinateSystem!==e.coordinateSystem&&(this.coordinateSystem=e.coordinateSystem,this.updateCoordinateSystem());const[a,r,o,l,c,h]=this.children,d=e.getRenderTarget(),u=e.getActiveCubeFace(),f=e.getActiveMipmapLevel(),g=e.xr.enabled;e.xr.enabled=!1;const b=n.texture.mipmapsAutoUpdate;n.texture.mipmapsAutoUpdate=!1;let m=!1;e.isWebGLRenderer===!0?m=e.state.buffers.depth.getReversed():m=e.reversedDepthBuffer,e.setRenderTarget(n,0,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,a),e.setRenderTarget(n,1,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,r),e.setRenderTarget(n,2,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,o),e.setRenderTarget(n,3,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,l),e.setRenderTarget(n,4,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,c),n.texture.mipmapsAutoUpdate=b,e.setRenderTarget(n,5,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,h),e.setRenderTarget(d,u,f),e.xr.enabled=g,n.texture.needsPMREMUpdate=!0}}class l_ extends Sn{constructor(e=[]){super(),this.isArrayCamera=!0,this.isMultiViewCamera=!1,this.cameras=e,this.perCameraFrustumCulled=!1}}const Rd="\\[\\]\\.:\\/",c_=new RegExp("["+Rd+"]","g"),Cd="[^"+Rd+"]",h_="[^"+Rd.replace("\\.","")+"]",d_=/((?:WC+[\/:])*)/.source.replace("WC",Cd),u_=/(WCOD+)?/.source.replace("WCOD",h_),f_=/(?:\.(WC+)(?:\[(.+)\])?)?/.source.replace("WC",Cd),p_=/\.(WC+)(?:\[(.+)\])?/.source.replace("WC",Cd),m_=new RegExp("^"+d_+u_+f_+p_+"$"),g_=["material","materials","bones","map"];class b_{constructor(e,t,n){const s=n||vt.parseTrackName(t);this._targetGroup=e,this._bindings=e.subscribe_(t,s)}getValue(e,t){this.bind();const n=this._targetGroup.nCachedObjects_,s=this._bindings[n];s!==void 0&&s.getValue(e,t)}setValue(e,t){const n=this._bindings;for(let s=this._targetGroup.nCachedObjects_,a=n.length;s!==a;++s)n[s].setValue(e,t)}bind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].bind()}unbind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].unbind()}}class vt{constructor(e,t,n){this.path=t,this.parsedPath=n||vt.parseTrackName(t),this.node=vt.findNode(e,this.parsedPath.nodeName),this.rootNode=e,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}static create(e,t,n){return e&&e.isAnimationObjectGroup?new vt.Composite(e,t,n):new vt(e,t,n)}static sanitizeNodeName(e){return e.replace(/\s/g,"_").replace(c_,"")}static parseTrackName(e){const t=m_.exec(e);if(t===null)throw new Error("THREE.PropertyBinding: Cannot parse trackName: "+e);const n={nodeName:t[2],objectName:t[3],objectIndex:t[4],propertyName:t[5],propertyIndex:t[6]},s=n.nodeName&&n.nodeName.lastIndexOf(".");if(s!==void 0&&s!==-1){const a=n.nodeName.substring(s+1);g_.indexOf(a)!==-1&&(n.nodeName=n.nodeName.substring(0,s),n.objectName=a)}if(n.propertyName===null||n.propertyName.length===0)throw new Error("THREE.PropertyBinding: can not parse propertyName from trackName: "+e);return n}static findNode(e,t){if(t===void 0||t===""||t==="."||t===-1||t===e.name||t===e.uuid)return e;if(e.skeleton){const n=e.skeleton.getBoneByName(t);if(n!==void 0)return n}if(e.children){const n=function(a){for(let r=0;r<a.length;r++){const o=a[r];if(o.name===t||o.uuid===t)return o;const l=n(o.children);if(l)return l}return null},s=n(e.children);if(s)return s}return null}_getValue_unavailable(){}_setValue_unavailable(){}_getValue_direct(e,t){e[t]=this.targetObject[this.propertyName]}_getValue_array(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)e[t++]=n[s]}_getValue_arrayElement(e,t){e[t]=this.resolvedProperty[this.propertyIndex]}_getValue_toArray(e,t){this.resolvedProperty.toArray(e,t)}_setValue_direct(e,t){this.targetObject[this.propertyName]=e[t]}_setValue_direct_setNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.needsUpdate=!0}_setValue_direct_setMatrixWorldNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_array(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++]}_setValue_array_setNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++];this.targetObject.needsUpdate=!0}_setValue_array_setMatrixWorldNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++];this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_arrayElement(e,t){this.resolvedProperty[this.propertyIndex]=e[t]}_setValue_arrayElement_setNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.needsUpdate=!0}_setValue_arrayElement_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_fromArray(e,t){this.resolvedProperty.fromArray(e,t)}_setValue_fromArray_setNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.needsUpdate=!0}_setValue_fromArray_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.matrixWorldNeedsUpdate=!0}_getValue_unbound(e,t){this.bind(),this.getValue(e,t)}_setValue_unbound(e,t){this.bind(),this.setValue(e,t)}bind(){let e=this.node;const t=this.parsedPath,n=t.objectName,s=t.propertyName;let a=t.propertyIndex;if(e||(e=vt.findNode(this.rootNode,t.nodeName),this.node=e),this.getValue=this._getValue_unavailable,this.setValue=this._setValue_unavailable,!e){Ne("PropertyBinding: No target node found for track: "+this.path+".");return}if(n){let c=t.objectIndex;switch(n){case"materials":if(!e.material){We("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.materials){We("PropertyBinding: Can not bind to material.materials as node.material does not have a materials array.",this);return}e=e.material.materials;break;case"bones":if(!e.skeleton){We("PropertyBinding: Can not bind to bones as node does not have a skeleton.",this);return}e=e.skeleton.bones;for(let h=0;h<e.length;h++)if(e[h].name===c){c=h;break}break;case"map":if("map"in e){e=e.map;break}if(!e.material){We("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.map){We("PropertyBinding: Can not bind to material.map as node.material does not have a map.",this);return}e=e.material.map;break;default:if(e[n]===void 0){We("PropertyBinding: Can not bind to objectName of node undefined.",this);return}e=e[n]}if(c!==void 0){if(e[c]===void 0){We("PropertyBinding: Trying to bind to objectIndex of objectName, but is undefined.",this,e);return}e=e[c]}}const r=e[s];if(r===void 0){const c=t.nodeName;We("PropertyBinding: Trying to update property for track: "+c+"."+s+" but it wasn't found.",e);return}let o=this.Versioning.None;this.targetObject=e,e.isMaterial===!0?o=this.Versioning.NeedsUpdate:e.isObject3D===!0&&(o=this.Versioning.MatrixWorldNeedsUpdate);let l=this.BindingType.Direct;if(a!==void 0){if(s==="morphTargetInfluences"){if(!e.geometry){We("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.",this);return}if(!e.geometry.morphAttributes){We("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.morphAttributes.",this);return}e.morphTargetDictionary[a]!==void 0&&(a=e.morphTargetDictionary[a])}l=this.BindingType.ArrayElement,this.resolvedProperty=r,this.propertyIndex=a}else r.fromArray!==void 0&&r.toArray!==void 0?(l=this.BindingType.HasFromToArray,this.resolvedProperty=r):Array.isArray(r)?(l=this.BindingType.EntireArray,this.resolvedProperty=r):this.propertyName=s;this.getValue=this.GetterByBindingType[l],this.setValue=this.SetterByBindingTypeAndVersioning[l][o]}unbind(){this.node=null,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}}vt.Composite=b_;vt.prototype.BindingType={Direct:0,EntireArray:1,ArrayElement:2,HasFromToArray:3};vt.prototype.Versioning={None:0,NeedsUpdate:1,MatrixWorldNeedsUpdate:2};vt.prototype.GetterByBindingType=[vt.prototype._getValue_direct,vt.prototype._getValue_array,vt.prototype._getValue_arrayElement,vt.prototype._getValue_toArray];vt.prototype.SetterByBindingTypeAndVersioning=[[vt.prototype._setValue_direct,vt.prototype._setValue_direct_setNeedsUpdate,vt.prototype._setValue_direct_setMatrixWorldNeedsUpdate],[vt.prototype._setValue_array,vt.prototype._setValue_array_setNeedsUpdate,vt.prototype._setValue_array_setMatrixWorldNeedsUpdate],[vt.prototype._setValue_arrayElement,vt.prototype._setValue_arrayElement_setNeedsUpdate,vt.prototype._setValue_arrayElement_setMatrixWorldNeedsUpdate],[vt.prototype._setValue_fromArray,vt.prototype._setValue_fromArray_setNeedsUpdate,vt.prototype._setValue_fromArray_setMatrixWorldNeedsUpdate]];const ff=new Xe;class Pd{constructor(e,t,n=0,s=1/0){this.ray=new Pa(e,t),this.near=n,this.far=s,this.camera=null,this.layers=new bd,this.params={Mesh:{},Line:{threshold:1},LOD:{},Points:{threshold:1},Sprite:{}}}set(e,t){this.ray.set(e,t)}setFromCamera(e,t){t.isPerspectiveCamera?(this.ray.origin.setFromMatrixPosition(t.matrixWorld),this.ray.direction.set(e.x,e.y,.5).unproject(t).sub(this.ray.origin).normalize(),this.camera=t):t.isOrthographicCamera?(this.ray.origin.set(e.x,e.y,t.projectionMatrix.elements[14]).unproject(t),this.ray.direction.set(0,0,-1).transformDirection(t.matrixWorld),this.camera=t):We("Raycaster: Unsupported camera type: "+t.type)}setFromXRController(e){return ff.identity().extractRotation(e.matrixWorld),this.ray.origin.setFromMatrixPosition(e.matrixWorld),this.ray.direction.set(0,0,-1).applyMatrix4(ff),this}intersectObject(e,t=!0,n=[]){return Nh(e,this,n,t),n.sort(pf),n}intersectObjects(e,t=!0,n=[]){for(let s=0,a=e.length;s<a;s++)Nh(e[s],this,n,t);return n.sort(pf),n}}function pf(i,e){return i.distance-e.distance}function Nh(i,e,t,n){let s=!0;if(i.layers.test(e.layers)&&i.raycast(e,t)===!1&&(s=!1),s===!0&&n===!0){const a=i.children;for(let r=0,o=a.length;r<o;r++)Nh(a[r],e,t,!0)}}class mf{constructor(e=1,t=0,n=0){this.radius=e,this.phi=t,this.theta=n}set(e,t,n){return this.radius=e,this.phi=t,this.theta=n,this}copy(e){return this.radius=e.radius,this.phi=e.phi,this.theta=e.theta,this}makeSafe(){return this.phi=tt(this.phi,1e-6,Math.PI-1e-6),this}setFromVector3(e){return this.setFromCartesianCoords(e.x,e.y,e.z)}setFromCartesianCoords(e,t,n){return this.radius=Math.sqrt(e*e+t*t+n*n),this.radius===0?(this.theta=0,this.phi=0):(this.theta=Math.atan2(e,n),this.phi=Math.acos(tt(t/this.radius,-1,1))),this}clone(){return new this.constructor().copy(this)}}class __ extends us{constructor(e,t=null){super(),this.object=e,this.domElement=t,this.enabled=!0,this.state=-1,this.keys={},this.mouseButtons={LEFT:null,MIDDLE:null,RIGHT:null},this.touches={ONE:null,TWO:null}}connect(e){this.domElement!==null&&this.disconnect(),this.domElement=e}disconnect(){}dispose(){}update(){}}function gf(i,e,t,n){const s=v_(n);switch(t){case im:return i*e;case cd:return i*e/s.components*s.byteLength;case hd:return i*e/s.components*s.byteLength;case Us:return i*e*2/s.components*s.byteLength;case dd:return i*e*2/s.components*s.byteLength;case sm:return i*e*3/s.components*s.byteLength;case Xn:return i*e*4/s.components*s.byteLength;case ud:return i*e*4/s.components*s.byteLength;case Go:case Ho:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case Vo:case Wo:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case th:case ih:return Math.max(i,16)*Math.max(e,8)/4;case eh:case nh:return Math.max(i,8)*Math.max(e,8)/2;case sh:case ah:case oh:case lh:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case rh:case tl:case ch:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case hh:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case dh:return Math.floor((i+4)/5)*Math.floor((e+3)/4)*16;case uh:return Math.floor((i+4)/5)*Math.floor((e+4)/5)*16;case fh:return Math.floor((i+5)/6)*Math.floor((e+4)/5)*16;case ph:return Math.floor((i+5)/6)*Math.floor((e+5)/6)*16;case mh:return Math.floor((i+7)/8)*Math.floor((e+4)/5)*16;case gh:return Math.floor((i+7)/8)*Math.floor((e+5)/6)*16;case bh:return Math.floor((i+7)/8)*Math.floor((e+7)/8)*16;case _h:return Math.floor((i+9)/10)*Math.floor((e+4)/5)*16;case vh:return Math.floor((i+9)/10)*Math.floor((e+5)/6)*16;case xh:return Math.floor((i+9)/10)*Math.floor((e+7)/8)*16;case yh:return Math.floor((i+9)/10)*Math.floor((e+9)/10)*16;case Sh:return Math.floor((i+11)/12)*Math.floor((e+9)/10)*16;case Mh:return Math.floor((i+11)/12)*Math.floor((e+11)/12)*16;case wh:case Th:case Eh:return Math.ceil(i/4)*Math.ceil(e/4)*16;case Ah:case Rh:return Math.ceil(i/4)*Math.ceil(e/4)*8;case nl:case Ch:return Math.ceil(i/4)*Math.ceil(e/4)*16}throw new Error(`Unable to determine texture byte length for ${t} format.`)}function v_(i){switch(i){case Mn:case Qp:return{byteLength:1,components:1};case Tr:case em:case jt:return{byteLength:2,components:1};case od:case ld:return{byteLength:2,components:4};case Si:case rd:case wn:return{byteLength:4,components:1};case tm:case nm:return{byteLength:4,components:3}}throw new Error(`THREE.TextureUtils: Unknown texture type ${i}.`)}typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("register",{detail:{revision:sd}}));typeof window<"u"&&(window.__THREE__?Ne("WARNING: Multiple instances of Three.js being imported."):window.__THREE__=sd);/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */function Im(){let i=null,e=!1,t=null,n=null;function s(a,r){n=i.requestAnimationFrame(s),t(a,r)}return{start:function(){e!==!0&&t!==null&&i!==null&&(n=i.requestAnimationFrame(s),e=!0)},stop:function(){i!==null&&i.cancelAnimationFrame(n),e=!1},setAnimationLoop:function(a){t=a},setContext:function(a){i=a}}}function x_(i){const e=new WeakMap;function t(o,l){const c=o.array,h=o.usage,d=c.byteLength,u=i.createBuffer();i.bindBuffer(l,u),i.bufferData(l,c,h),o.onUploadCallback();let f;if(c instanceof Float32Array)f=i.FLOAT;else if(typeof Float16Array<"u"&&c instanceof Float16Array)f=i.HALF_FLOAT;else if(c instanceof Uint16Array)o.isFloat16BufferAttribute?f=i.HALF_FLOAT:f=i.UNSIGNED_SHORT;else if(c instanceof Int16Array)f=i.SHORT;else if(c instanceof Uint32Array)f=i.UNSIGNED_INT;else if(c instanceof Int32Array)f=i.INT;else if(c instanceof Int8Array)f=i.BYTE;else if(c instanceof Uint8Array)f=i.UNSIGNED_BYTE;else if(c instanceof Uint8ClampedArray)f=i.UNSIGNED_BYTE;else throw new Error("THREE.WebGLAttributes: Unsupported buffer data format: "+c);return{buffer:u,type:f,bytesPerElement:c.BYTES_PER_ELEMENT,version:o.version,size:d}}function n(o,l,c){const h=l.array,d=l.updateRanges;if(i.bindBuffer(c,o),d.length===0)i.bufferSubData(c,0,h);else{d.sort((f,g)=>f.start-g.start);let u=0;for(let f=1;f<d.length;f++){const g=d[u],b=d[f];b.start<=g.start+g.count+1?g.count=Math.max(g.count,b.start+b.count-g.start):(++u,d[u]=b)}d.length=u+1;for(let f=0,g=d.length;f<g;f++){const b=d[f];i.bufferSubData(c,b.start*h.BYTES_PER_ELEMENT,h,b.start,b.count)}l.clearUpdateRanges()}l.onUploadCallback()}function s(o){return o.isInterleavedBufferAttribute&&(o=o.data),e.get(o)}function a(o){o.isInterleavedBufferAttribute&&(o=o.data);const l=e.get(o);l&&(i.deleteBuffer(l.buffer),e.delete(o))}function r(o,l){if(o.isInterleavedBufferAttribute&&(o=o.data),o.isGLBufferAttribute){const h=e.get(o);(!h||h.version<o.version)&&e.set(o,{buffer:o.buffer,type:o.type,bytesPerElement:o.elementSize,version:o.version});return}const c=e.get(o);if(c===void 0)e.set(o,t(o,l));else if(c.version<o.version){if(c.size!==o.array.byteLength)throw new Error("THREE.WebGLAttributes: The size of the buffer attribute's array buffer does not match the original size. Resizing buffer attributes is not supported.");n(c.buffer,o,l),c.version=o.version}}return{get:s,remove:a,update:r}}var y_=`#ifdef USE_ALPHAHASH
	if ( diffuseColor.a < getAlphaHashThreshold( vPosition ) ) discard;
#endif`,S_=`#ifdef USE_ALPHAHASH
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
#endif`,M_=`#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, vAlphaMapUv ).g;
#endif`,w_=`#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`,T_=`#ifdef USE_ALPHATEST
	#ifdef ALPHA_TO_COVERAGE
	diffuseColor.a = smoothstep( alphaTest, alphaTest + fwidth( diffuseColor.a ), diffuseColor.a );
	if ( diffuseColor.a == 0.0 ) discard;
	#else
	if ( diffuseColor.a < alphaTest ) discard;
	#endif
#endif`,E_=`#ifdef USE_ALPHATEST
	uniform float alphaTest;
#endif`,A_=`#ifdef USE_AOMAP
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
#endif`,R_=`#ifdef USE_AOMAP
	uniform sampler2D aoMap;
	uniform float aoMapIntensity;
#endif`,C_=`#ifdef USE_BATCHING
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
#endif`,P_=`#ifdef USE_BATCHING
	mat4 batchingMatrix = getBatchingMatrix( getIndirectIndex( gl_DrawID ) );
#endif`,D_=`vec3 transformed = vec3( position );
#ifdef USE_ALPHAHASH
	vPosition = vec3( position );
#endif`,L_=`vec3 objectNormal = vec3( normal );
#ifdef USE_TANGENT
	vec3 objectTangent = vec3( tangent.xyz );
#endif`,I_=`float G_BlinnPhong_Implicit( ) {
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
} // validated`,N_=`#ifdef USE_IRIDESCENCE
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
#endif`,F_=`#ifdef USE_BUMPMAP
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
#endif`,U_=`#if NUM_CLIPPING_PLANES > 0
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
#endif`,O_=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
	uniform vec4 clippingPlanes[ NUM_CLIPPING_PLANES ];
#endif`,k_=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
#endif`,B_=`#if NUM_CLIPPING_PLANES > 0
	vClipPosition = - mvPosition.xyz;
#endif`,z_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	diffuseColor *= vColor;
#endif`,G_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	varying vec4 vColor;
#endif`,H_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	varying vec4 vColor;
#endif`,V_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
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
#endif`,W_=`#define PI 3.141592653589793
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
} // validated`,q_=`vec3 transformedNormal = objectNormal;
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
#endif`,X_=`#ifdef USE_DISPLACEMENTMAP
	uniform sampler2D displacementMap;
	uniform float displacementScale;
	uniform float displacementBias;
#endif`,j_=`#ifdef USE_DISPLACEMENTMAP
	transformed += normalize( objectNormal ) * ( texture2D( displacementMap, vDisplacementMapUv ).x * displacementScale + displacementBias );
#endif`,K_=`#ifdef USE_EMISSIVEMAP
	vec4 emissiveColor = texture2D( emissiveMap, vEmissiveMapUv );
	#ifdef DECODE_VIDEO_TEXTURE_EMISSIVE
		emissiveColor = sRGBTransferEOTF( emissiveColor );
	#endif
	totalEmissiveRadiance *= emissiveColor.rgb;
#endif`,$_=`#ifdef USE_EMISSIVEMAP
	uniform sampler2D emissiveMap;
#endif`,Y_="gl_FragColor = linearToOutputTexel( gl_FragColor );",J_=`vec4 LinearTransferOETF( in vec4 value ) {
	return value;
}
vec4 sRGBTransferEOTF( in vec4 value ) {
	return vec4( mix( pow( value.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), value.rgb * 0.0773993808, vec3( lessThanEqual( value.rgb, vec3( 0.04045 ) ) ) ), value.a );
}
vec4 sRGBTransferOETF( in vec4 value ) {
	return vec4( mix( pow( value.rgb, vec3( 0.41666 ) ) * 1.055 - vec3( 0.055 ), value.rgb * 12.92, vec3( lessThanEqual( value.rgb, vec3( 0.0031308 ) ) ) ), value.a );
}`,Z_=`#ifdef USE_ENVMAP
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
#endif`,Q_=`#ifdef USE_ENVMAP
	uniform float envMapIntensity;
	uniform mat3 envMapRotation;
	uniform samplerCube envMap;
	#ifdef ENVMAP_TYPE_PMREM
		float roughnessToMip( const in float roughness ) {
			float r = clamp( roughness, 0.0, 1.0 );
			return ENVMAP_MAX_LOD * r * ( 2.0 - r );
		}
	#endif
#endif`,ev=`#ifdef USE_ENVMAP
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
#endif`,tv=`#ifdef USE_ENVMAP
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		
		varying vec3 vWorldPosition;
	#else
		varying vec3 vReflect;
		uniform float refractionRatio;
	#endif
#endif`,nv=`#ifdef USE_ENVMAP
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
#endif`,iv=`#ifdef USE_FOG
	vFogDepth = - mvPosition.z;
#endif`,sv=`#ifdef USE_FOG
	varying float vFogDepth;
#endif`,av=`#ifdef USE_FOG
	#ifdef FOG_EXP2
		float fogFactor = 1.0 - exp( - fogDensity * fogDensity * vFogDepth * vFogDepth );
	#else
		float fogFactor = smoothstep( fogNear, fogFar, vFogDepth );
	#endif
	gl_FragColor.rgb = mix( gl_FragColor.rgb, fogColor, fogFactor );
#endif`,rv=`#ifdef USE_FOG
	uniform vec3 fogColor;
	varying float vFogDepth;
	#ifdef FOG_EXP2
		uniform float fogDensity;
	#else
		uniform float fogNear;
		uniform float fogFar;
	#endif
#endif`,ov=`#ifdef USE_GRADIENTMAP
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
}`,lv=`#ifdef USE_LIGHTMAP
	uniform sampler2D lightMap;
	uniform float lightMapIntensity;
#endif`,cv=`LambertMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularStrength = specularStrength;`,hv=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Lambert`,dv=`uniform bool receiveShadow;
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
#include <lightprobes_pars_fragment>`,uv=`#ifdef USE_ENVMAP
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
#endif`,fv=`ToonMaterial material;
material.diffuseColor = diffuseColor.rgb;`,pv=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Toon`,mv=`BlinnPhongMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularColor = specular;
material.specularShininess = shininess;
material.specularStrength = specularStrength;`,gv=`varying vec3 vViewPosition;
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
#define RE_IndirectDiffuse		RE_IndirectDiffuse_BlinnPhong`,bv=`PhysicalMaterial material;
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
#endif`,_v=`uniform sampler2D dfgLUT;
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
}`,vv=`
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
#endif`,xv=`#if defined( RE_IndirectDiffuse )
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
#endif`,yv=`#if defined( RE_IndirectDiffuse )
	#if defined( LAMBERT ) || defined( PHONG )
		irradiance += iblIrradiance;
	#endif
	RE_IndirectDiffuse( irradiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif
#if defined( RE_IndirectSpecular )
	RE_IndirectSpecular( radiance, iblIrradiance, clearcoatRadiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif`,Sv=`#if NUM_LIGHT_PROBE_GRIDS > 0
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
#endif`,Mv=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	gl_FragDepth = vIsPerspective == 0.0 ? gl_FragCoord.z : log2( vFragDepth ) * logDepthBufFC * 0.5;
#endif`,wv=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	uniform float logDepthBufFC;
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,Tv=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,Ev=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	vFragDepth = 1.0 + gl_Position.w;
	vIsPerspective = float( isPerspectiveMatrix( projectionMatrix ) );
#endif`,Av=`#ifdef USE_MAP
	vec4 sampledDiffuseColor = texture2D( map, vMapUv );
	#ifdef DECODE_VIDEO_TEXTURE
		sampledDiffuseColor = sRGBTransferEOTF( sampledDiffuseColor );
	#endif
	diffuseColor *= sampledDiffuseColor;
#endif`,Rv=`#ifdef USE_MAP
	uniform sampler2D map;
#endif`,Cv=`#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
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
#endif`,Pv=`#if defined( USE_POINTS_UV )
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
#endif`,Dv=`float metalnessFactor = metalness;
#ifdef USE_METALNESSMAP
	vec4 texelMetalness = texture2D( metalnessMap, vMetalnessMapUv );
	metalnessFactor *= texelMetalness.b;
#endif`,Lv=`#ifdef USE_METALNESSMAP
	uniform sampler2D metalnessMap;
#endif`,Iv=`#ifdef USE_INSTANCING_MORPH
	float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	float morphTargetBaseInfluence = texelFetch( morphTexture, ivec2( 0, gl_InstanceID ), 0 ).r;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		morphTargetInfluences[i] =  texelFetch( morphTexture, ivec2( i + 1, gl_InstanceID ), 0 ).r;
	}
#endif`,Nv=`#if defined( USE_MORPHCOLORS )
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
#endif`,Fv=`#ifdef USE_MORPHNORMALS
	objectNormal *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) objectNormal += getMorph( gl_VertexID, i, 1 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,Uv=`#ifdef USE_MORPHTARGETS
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
#endif`,Ov=`#ifdef USE_MORPHTARGETS
	transformed *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) transformed += getMorph( gl_VertexID, i, 0 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,kv=`float faceDirection = gl_FrontFacing ? 1.0 : - 1.0;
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
vec3 nonPerturbedNormal = normal;`,Bv=`#ifdef USE_NORMALMAP_OBJECTSPACE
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
#endif`,zv=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,Gv=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,Hv=`#ifndef FLAT_SHADED
	vNormal = normalize( transformedNormal );
	#ifdef USE_TANGENT
		vTangent = normalize( transformedTangent );
		vBitangent = normalize( cross( vNormal, vTangent ) * tangent.w );
		#ifdef FLIP_SIDED
			vBitangent = - vBitangent;
		#endif
	#endif
#endif`,Vv=`#ifdef USE_NORMALMAP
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
#endif`,Wv=`#ifdef USE_CLEARCOAT
	vec3 clearcoatNormal = nonPerturbedNormal;
#endif`,qv=`#ifdef USE_CLEARCOAT_NORMALMAP
	vec3 clearcoatMapN = texture2D( clearcoatNormalMap, vClearcoatNormalMapUv ).xyz * 2.0 - 1.0;
	clearcoatMapN.xy *= clearcoatNormalScale;
	clearcoatNormal = normalize( tbn2 * clearcoatMapN );
#endif`,Xv=`#ifdef USE_CLEARCOATMAP
	uniform sampler2D clearcoatMap;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform sampler2D clearcoatNormalMap;
	uniform vec2 clearcoatNormalScale;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform sampler2D clearcoatRoughnessMap;
#endif`,jv=`#ifdef USE_IRIDESCENCEMAP
	uniform sampler2D iridescenceMap;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform sampler2D iridescenceThicknessMap;
#endif`,Kv=`#ifdef OPAQUE
diffuseColor.a = 1.0;
#endif
#ifdef USE_TRANSMISSION
diffuseColor.a *= material.transmissionAlpha;
#endif
gl_FragColor = vec4( outgoingLight, diffuseColor.a );`,$v=`vec3 packNormalToRGB( const in vec3 normal ) {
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
}`,Yv=`#ifdef PREMULTIPLIED_ALPHA
	gl_FragColor.rgb *= gl_FragColor.a;
#endif`,Jv=`vec4 mvPosition = vec4( transformed, 1.0 );
#ifdef USE_BATCHING
	mvPosition = batchingMatrix * mvPosition;
#endif
#ifdef USE_INSTANCING
	mvPosition = instanceMatrix * mvPosition;
#endif
mvPosition = modelViewMatrix * mvPosition;
gl_Position = projectionMatrix * mvPosition;`,Zv=`#ifdef DITHERING
	gl_FragColor.rgb = dithering( gl_FragColor.rgb );
#endif`,Qv=`#ifdef DITHERING
	vec3 dithering( vec3 color ) {
		float grid_position = rand( gl_FragCoord.xy );
		vec3 dither_shift_RGB = vec3( 0.25 / 255.0, -0.25 / 255.0, 0.25 / 255.0 );
		dither_shift_RGB = mix( 2.0 * dither_shift_RGB, -2.0 * dither_shift_RGB, grid_position );
		return color + dither_shift_RGB;
	}
#endif`,ex=`float roughnessFactor = roughness;
#ifdef USE_ROUGHNESSMAP
	vec4 texelRoughness = texture2D( roughnessMap, vRoughnessMapUv );
	roughnessFactor *= texelRoughness.g;
#endif`,tx=`#ifdef USE_ROUGHNESSMAP
	uniform sampler2D roughnessMap;
#endif`,nx=`#if NUM_SPOT_LIGHT_COORDS > 0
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
#endif`,ix=`#if NUM_SPOT_LIGHT_COORDS > 0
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
#endif`,sx=`#if ( defined( USE_SHADOWMAP ) && ( NUM_DIR_LIGHT_SHADOWS > 0 || NUM_SUN_LIGHT_SHADOWS > 0 || NUM_POINT_LIGHT_SHADOWS > 0 ) ) || ( NUM_SPOT_LIGHT_COORDS > 0 )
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
#endif`,ax=`float getShadowMask() {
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
}`,rx=`#ifdef USE_SKINNING
	mat4 boneMatX = getBoneMatrix( skinIndex.x );
	mat4 boneMatY = getBoneMatrix( skinIndex.y );
	mat4 boneMatZ = getBoneMatrix( skinIndex.z );
	mat4 boneMatW = getBoneMatrix( skinIndex.w );
#endif`,ox=`#ifdef USE_SKINNING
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
#endif`,lx=`#ifdef USE_SKINNING
	vec4 skinVertex = bindMatrix * vec4( transformed, 1.0 );
	vec4 skinned = vec4( 0.0 );
	skinned += boneMatX * skinVertex * skinWeight.x;
	skinned += boneMatY * skinVertex * skinWeight.y;
	skinned += boneMatZ * skinVertex * skinWeight.z;
	skinned += boneMatW * skinVertex * skinWeight.w;
	transformed = ( bindMatrixInverse * skinned ).xyz;
#endif`,cx=`#ifdef USE_SKINNING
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
#endif`,hx=`float specularStrength;
#ifdef USE_SPECULARMAP
	vec4 texelSpecular = texture2D( specularMap, vSpecularMapUv );
	specularStrength = texelSpecular.r;
#else
	specularStrength = 1.0;
#endif`,dx=`#ifdef USE_SPECULARMAP
	uniform sampler2D specularMap;
#endif`,ux=`#if defined( TONE_MAPPING )
	gl_FragColor.rgb = toneMapping( gl_FragColor.rgb );
#endif`,fx=`#ifndef saturate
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
vec3 CustomToneMapping( vec3 color ) { return color; }`,px=`#ifdef USE_TRANSMISSION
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
#endif`,mx=`#ifdef USE_TRANSMISSION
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
#endif`,gx=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,bx=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,_x=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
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
#endif`,vx=`#if defined( USE_ENVMAP ) || defined( DISTANCE ) || defined ( USE_SHADOWMAP ) || defined ( USE_TRANSMISSION ) || NUM_SPOT_LIGHT_COORDS > 0
	vec4 worldPosition = vec4( transformed, 1.0 );
	#ifdef USE_BATCHING
		worldPosition = batchingMatrix * worldPosition;
	#endif
	#ifdef USE_INSTANCING
		worldPosition = instanceMatrix * worldPosition;
	#endif
	worldPosition = modelMatrix * worldPosition;
#endif`;const xx=`varying vec2 vUv;
uniform mat3 uvTransform;
void main() {
	vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	gl_Position = vec4( position.xy, 1.0, 1.0 );
}`,yx=`uniform sampler2D t2D;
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
}`,Sx=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,Mx=`uniform float backgroundBlurriness;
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
}`,wx=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,Tx=`uniform samplerCube tCube;
uniform float tFlip;
uniform float opacity;
varying vec3 vWorldDirection;
void main() {
	vec4 texColor = textureCube( tCube, vec3( tFlip * vWorldDirection.x, vWorldDirection.yz ) );
	gl_FragColor = texColor;
	gl_FragColor.a *= opacity;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Ex=`#include <common>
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
}`,Ax=`#if DEPTH_PACKING == 3200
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
}`,Rx=`#define DISTANCE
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
}`,Cx=`#define DISTANCE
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
}`,Px=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
}`,Dx=`uniform sampler2D tEquirect;
varying vec3 vWorldDirection;
#include <common>
void main() {
	vec3 direction = normalize( vWorldDirection );
	vec2 sampleUV = equirectUv( direction );
	gl_FragColor = texture2D( tEquirect, sampleUV );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Lx=`uniform float scale;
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
}`,Ix=`uniform vec3 diffuse;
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
}`,Nx=`#include <common>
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
}`,Fx=`uniform vec3 diffuse;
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
}`,Ux=`#define LAMBERT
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
}`,Ox=`#define LAMBERT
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
}`,kx=`#define MATCAP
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
}`,Bx=`#define MATCAP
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
}`,zx=`#define NORMAL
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
}`,Gx=`#define NORMAL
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
}`,Hx=`#define PHONG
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
}`,Vx=`#define PHONG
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
}`,Wx=`#define STANDARD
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
}`,qx=`#define STANDARD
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
}`,Xx=`#define TOON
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
}`,jx=`#define TOON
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
}`,Kx=`uniform float size;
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
}`,$x=`uniform vec3 diffuse;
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
}`,Yx=`#include <common>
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
}`,Jx=`uniform vec3 color;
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
}`,Zx=`uniform float rotation;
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
}`,Qx=`uniform vec3 diffuse;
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
}`,Qe={alphahash_fragment:y_,alphahash_pars_fragment:S_,alphamap_fragment:M_,alphamap_pars_fragment:w_,alphatest_fragment:T_,alphatest_pars_fragment:E_,aomap_fragment:A_,aomap_pars_fragment:R_,batching_pars_vertex:C_,batching_vertex:P_,begin_vertex:D_,beginnormal_vertex:L_,bsdfs:I_,iridescence_fragment:N_,bumpmap_pars_fragment:F_,clipping_planes_fragment:U_,clipping_planes_pars_fragment:O_,clipping_planes_pars_vertex:k_,clipping_planes_vertex:B_,color_fragment:z_,color_pars_fragment:G_,color_pars_vertex:H_,color_vertex:V_,common:W_,defaultnormal_vertex:q_,displacementmap_pars_vertex:X_,displacementmap_vertex:j_,emissivemap_fragment:K_,emissivemap_pars_fragment:$_,colorspace_fragment:Y_,colorspace_pars_fragment:J_,envmap_fragment:Z_,envmap_common_pars_fragment:Q_,envmap_pars_fragment:ev,envmap_pars_vertex:tv,envmap_physical_pars_fragment:uv,envmap_vertex:nv,fog_vertex:iv,fog_pars_vertex:sv,fog_fragment:av,fog_pars_fragment:rv,gradientmap_pars_fragment:ov,lightmap_pars_fragment:lv,lights_lambert_fragment:cv,lights_lambert_pars_fragment:hv,lights_pars_begin:dv,lights_toon_fragment:fv,lights_toon_pars_fragment:pv,lights_phong_fragment:mv,lights_phong_pars_fragment:gv,lights_physical_fragment:bv,lights_physical_pars_fragment:_v,lights_fragment_begin:vv,lights_fragment_maps:xv,lights_fragment_end:yv,lightprobes_pars_fragment:Sv,logdepthbuf_fragment:Mv,logdepthbuf_pars_fragment:wv,logdepthbuf_pars_vertex:Tv,logdepthbuf_vertex:Ev,map_fragment:Av,map_pars_fragment:Rv,map_particle_fragment:Cv,map_particle_pars_fragment:Pv,metalnessmap_fragment:Dv,metalnessmap_pars_fragment:Lv,morphinstance_vertex:Iv,morphcolor_vertex:Nv,morphnormal_vertex:Fv,morphtarget_pars_vertex:Uv,morphtarget_vertex:Ov,normal_fragment_begin:kv,normal_fragment_maps:Bv,normal_pars_fragment:zv,normal_pars_vertex:Gv,normal_vertex:Hv,normalmap_pars_fragment:Vv,clearcoat_normal_fragment_begin:Wv,clearcoat_normal_fragment_maps:qv,clearcoat_pars_fragment:Xv,iridescence_pars_fragment:jv,opaque_fragment:Kv,packing:$v,premultiplied_alpha_fragment:Yv,project_vertex:Jv,dithering_fragment:Zv,dithering_pars_fragment:Qv,roughnessmap_fragment:ex,roughnessmap_pars_fragment:tx,shadowmap_pars_fragment:nx,shadowmap_pars_vertex:ix,shadowmap_vertex:sx,shadowmask_pars_fragment:ax,skinbase_vertex:rx,skinning_pars_vertex:ox,skinning_vertex:lx,skinnormal_vertex:cx,specularmap_fragment:hx,specularmap_pars_fragment:dx,tonemapping_fragment:ux,tonemapping_pars_fragment:fx,transmission_fragment:px,transmission_pars_fragment:mx,uv_pars_fragment:gx,uv_pars_vertex:bx,uv_vertex:_x,worldpos_vertex:vx,background_vert:xx,background_frag:yx,backgroundCube_vert:Sx,backgroundCube_frag:Mx,cube_vert:wx,cube_frag:Tx,depth_vert:Ex,depth_frag:Ax,distance_vert:Rx,distance_frag:Cx,equirect_vert:Px,equirect_frag:Dx,linedashed_vert:Lx,linedashed_frag:Ix,meshbasic_vert:Nx,meshbasic_frag:Fx,meshlambert_vert:Ux,meshlambert_frag:Ox,meshmatcap_vert:kx,meshmatcap_frag:Bx,meshnormal_vert:zx,meshnormal_frag:Gx,meshphong_vert:Hx,meshphong_frag:Vx,meshphysical_vert:Wx,meshphysical_frag:qx,meshtoon_vert:Xx,meshtoon_frag:jx,points_vert:Kx,points_frag:$x,shadow_vert:Yx,shadow_frag:Jx,sprite_vert:Zx,sprite_frag:Qx},Me={common:{diffuse:{value:new Ie(16777215)},opacity:{value:1},map:{value:null},mapTransform:{value:new Ye},alphaMap:{value:null},alphaMapTransform:{value:new Ye},alphaTest:{value:0}},specularmap:{specularMap:{value:null},specularMapTransform:{value:new Ye}},envmap:{envMap:{value:null},envMapRotation:{value:new Ye},reflectivity:{value:1},ior:{value:1.5},refractionRatio:{value:.98},dfgLUT:{value:null}},aomap:{aoMap:{value:null},aoMapIntensity:{value:1},aoMapTransform:{value:new Ye}},lightmap:{lightMap:{value:null},lightMapIntensity:{value:1},lightMapTransform:{value:new Ye}},bumpmap:{bumpMap:{value:null},bumpMapTransform:{value:new Ye},bumpScale:{value:1}},normalmap:{normalMap:{value:null},normalMapTransform:{value:new Ye},normalScale:{value:new Ee(1,1)}},displacementmap:{displacementMap:{value:null},displacementMapTransform:{value:new Ye},displacementScale:{value:1},displacementBias:{value:0}},emissivemap:{emissiveMap:{value:null},emissiveMapTransform:{value:new Ye}},metalnessmap:{metalnessMap:{value:null},metalnessMapTransform:{value:new Ye}},roughnessmap:{roughnessMap:{value:null},roughnessMapTransform:{value:new Ye}},gradientmap:{gradientMap:{value:null}},fog:{fogDensity:{value:25e-5},fogNear:{value:1},fogFar:{value:2e3},fogColor:{value:new Ie(16777215)}},lights:{ambientLightColor:{value:[]},lightProbe:{value:[]},sunLights:{value:[],properties:{direction:{},color:{}}},sunLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},sunShadowMatrix:{value:[]},sunShadowCascade:{value:[]},directionalLights:{value:[],properties:{direction:{},color:{}}},directionalLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},directionalShadowMatrix:{value:[]},spotLights:{value:[],properties:{color:{},position:{},direction:{},distance:{},coneCos:{},penumbraCos:{},decay:{}}},spotLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},spotLightMap:{value:[]},spotLightMatrix:{value:[]},pointLights:{value:[],properties:{color:{},position:{},decay:{},distance:{}}},pointLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{},shadowCameraNear:{},shadowCameraFar:{}}},pointShadowMatrix:{value:[]},hemisphereLights:{value:[],properties:{direction:{},skyColor:{},groundColor:{}}},rectAreaLights:{value:[],properties:{color:{},position:{},width:{},height:{}}},ltc_1:{value:null},ltc_2:{value:null},probesSH:{value:[]},probesMin:{value:[]},probesMax:{value:[]},probesResolution:{value:[]}},points:{diffuse:{value:new Ie(16777215)},opacity:{value:1},size:{value:1},scale:{value:1},map:{value:null},alphaMap:{value:null},alphaMapTransform:{value:new Ye},alphaTest:{value:0},uvTransform:{value:new Ye}},sprite:{diffuse:{value:new Ie(16777215)},opacity:{value:1},center:{value:new Ee(.5,.5)},rotation:{value:0},map:{value:null},mapTransform:{value:new Ye},alphaMap:{value:null},alphaMapTransform:{value:new Ye},alphaTest:{value:0}}},mi={basic:{uniforms:gn([Me.common,Me.specularmap,Me.envmap,Me.aomap,Me.lightmap,Me.fog]),vertexShader:Qe.meshbasic_vert,fragmentShader:Qe.meshbasic_frag},lambert:{uniforms:gn([Me.common,Me.specularmap,Me.envmap,Me.aomap,Me.lightmap,Me.emissivemap,Me.bumpmap,Me.normalmap,Me.displacementmap,Me.fog,Me.lights,{emissive:{value:new Ie(0)},envMapIntensity:{value:1}}]),vertexShader:Qe.meshlambert_vert,fragmentShader:Qe.meshlambert_frag},phong:{uniforms:gn([Me.common,Me.specularmap,Me.envmap,Me.aomap,Me.lightmap,Me.emissivemap,Me.bumpmap,Me.normalmap,Me.displacementmap,Me.fog,Me.lights,{emissive:{value:new Ie(0)},specular:{value:new Ie(1118481)},shininess:{value:30},envMapIntensity:{value:1}}]),vertexShader:Qe.meshphong_vert,fragmentShader:Qe.meshphong_frag},standard:{uniforms:gn([Me.common,Me.envmap,Me.aomap,Me.lightmap,Me.emissivemap,Me.bumpmap,Me.normalmap,Me.displacementmap,Me.roughnessmap,Me.metalnessmap,Me.fog,Me.lights,{emissive:{value:new Ie(0)},roughness:{value:1},metalness:{value:0},envMapIntensity:{value:1}}]),vertexShader:Qe.meshphysical_vert,fragmentShader:Qe.meshphysical_frag},toon:{uniforms:gn([Me.common,Me.aomap,Me.lightmap,Me.emissivemap,Me.bumpmap,Me.normalmap,Me.displacementmap,Me.gradientmap,Me.fog,Me.lights,{emissive:{value:new Ie(0)}}]),vertexShader:Qe.meshtoon_vert,fragmentShader:Qe.meshtoon_frag},matcap:{uniforms:gn([Me.common,Me.bumpmap,Me.normalmap,Me.displacementmap,Me.fog,{matcap:{value:null}}]),vertexShader:Qe.meshmatcap_vert,fragmentShader:Qe.meshmatcap_frag},points:{uniforms:gn([Me.points,Me.fog]),vertexShader:Qe.points_vert,fragmentShader:Qe.points_frag},dashed:{uniforms:gn([Me.common,Me.fog,{scale:{value:1},dashSize:{value:1},totalSize:{value:2}}]),vertexShader:Qe.linedashed_vert,fragmentShader:Qe.linedashed_frag},depth:{uniforms:gn([Me.common,Me.displacementmap]),vertexShader:Qe.depth_vert,fragmentShader:Qe.depth_frag},normal:{uniforms:gn([Me.common,Me.bumpmap,Me.normalmap,Me.displacementmap,{opacity:{value:1}}]),vertexShader:Qe.meshnormal_vert,fragmentShader:Qe.meshnormal_frag},sprite:{uniforms:gn([Me.sprite,Me.fog]),vertexShader:Qe.sprite_vert,fragmentShader:Qe.sprite_frag},background:{uniforms:{uvTransform:{value:new Ye},t2D:{value:null},backgroundIntensity:{value:1}},vertexShader:Qe.background_vert,fragmentShader:Qe.background_frag},backgroundCube:{uniforms:{envMap:{value:null},backgroundBlurriness:{value:0},backgroundIntensity:{value:1},backgroundRotation:{value:new Ye}},vertexShader:Qe.backgroundCube_vert,fragmentShader:Qe.backgroundCube_frag},cube:{uniforms:{tCube:{value:null},tFlip:{value:-1},opacity:{value:1}},vertexShader:Qe.cube_vert,fragmentShader:Qe.cube_frag},equirect:{uniforms:{tEquirect:{value:null}},vertexShader:Qe.equirect_vert,fragmentShader:Qe.equirect_frag},distance:{uniforms:gn([Me.common,Me.displacementmap,{referencePosition:{value:new N},nearDistance:{value:1},farDistance:{value:1e3}}]),vertexShader:Qe.distance_vert,fragmentShader:Qe.distance_frag},shadow:{uniforms:gn([Me.lights,Me.fog,{color:{value:new Ie(0)},opacity:{value:1}}]),vertexShader:Qe.shadow_vert,fragmentShader:Qe.shadow_frag}};mi.physical={uniforms:gn([mi.standard.uniforms,{clearcoat:{value:0},clearcoatMap:{value:null},clearcoatMapTransform:{value:new Ye},clearcoatNormalMap:{value:null},clearcoatNormalMapTransform:{value:new Ye},clearcoatNormalScale:{value:new Ee(1,1)},clearcoatRoughness:{value:0},clearcoatRoughnessMap:{value:null},clearcoatRoughnessMapTransform:{value:new Ye},diffuseRoughness:{value:0},diffuseRoughnessMap:{value:null},diffuseRoughnessMapTransform:{value:new Ye},dispersion:{value:0},retroreflectivity:{value:0},iridescence:{value:0},iridescenceMap:{value:null},iridescenceMapTransform:{value:new Ye},iridescenceIOR:{value:1.3},iridescenceThicknessMinimum:{value:100},iridescenceThicknessMaximum:{value:400},iridescenceThicknessMap:{value:null},iridescenceThicknessMapTransform:{value:new Ye},sheen:{value:0},sheenColor:{value:new Ie(0)},sheenColorMap:{value:null},sheenColorMapTransform:{value:new Ye},sheenRoughness:{value:1},sheenRoughnessMap:{value:null},sheenRoughnessMapTransform:{value:new Ye},transmission:{value:0},transmissionMap:{value:null},transmissionMapTransform:{value:new Ye},transmissionSamplerSize:{value:new Ee},transmissionSamplerMap:{value:null},thickness:{value:0},thicknessMap:{value:null},thicknessMapTransform:{value:new Ye},attenuationDistance:{value:0},attenuationColor:{value:new Ie(0)},specularColor:{value:new Ie(1,1,1)},specularColorMap:{value:null},specularColorMapTransform:{value:new Ye},specularIntensity:{value:1},specularIntensityMap:{value:null},specularIntensityMapTransform:{value:new Ye},anisotropyVector:{value:new Ee},anisotropyMap:{value:null},anisotropyMapTransform:{value:new Ye}}]),vertexShader:Qe.meshphysical_vert,fragmentShader:Qe.meshphysical_frag};const So={r:0,b:0,g:0},ey=new Xe,Nm=new Ye;Nm.set(-1,0,0,0,1,0,0,0,1);function ty(i,e,t,n,s,a){const r=new Ie(0);let o=s===!0?0:1,l,c,h=null,d=0,u=null;function f(x){let y=x.isScene===!0?x.background:null;if(y&&y.isTexture){const v=x.backgroundBlurriness>0;y=e.get(y,v)}return y}function g(x){let y=!1;const v=f(x);v===null?m(r,o):v&&v.isColor&&(m(v,1),y=!0);const S=i.xr.getEnvironmentBlendMode();S==="additive"?t.buffers.color.setClear(0,0,0,1,a):S==="alpha-blend"&&t.buffers.color.setClear(0,0,0,0,a),(i.autoClear||y)&&(t.buffers.depth.setTest(!0),t.buffers.depth.setMask(!0),t.buffers.color.setMask(!0),i.clear(i.autoClearColor,i.autoClearDepth,i.autoClearStencil))}function b(x,y){const v=f(y);v&&v.isCubeTexture?(c===void 0&&(c=new it(new ri(1,1,1),new It({name:"BackgroundCubeMaterial",uniforms:Ea(mi.backgroundCube.uniforms),vertexShader:mi.backgroundCube.vertexShader,fragmentShader:mi.backgroundCube.fragmentShader,side:fn,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),c.geometry.deleteAttribute("normal"),c.geometry.deleteAttribute("uv"),c.onBeforeRender=function(S,T,_){this.matrixWorld.copyPosition(_.matrixWorld)},Object.defineProperty(c.material,"envMap",{get:function(){return this.uniforms.envMap.value}}),n.update(c)),c.material.uniforms.envMap.value=v,c.material.uniforms.backgroundBlurriness.value=y.backgroundBlurriness,c.material.uniforms.backgroundIntensity.value=y.backgroundIntensity,c.material.uniforms.backgroundRotation.value.setFromMatrix4(ey.makeRotationFromEuler(y.backgroundRotation)).transpose(),v.isRenderTargetTexture===!1&&c.material.uniforms.backgroundRotation.value.premultiply(Nm),c.material.toneMapped=st.getTransfer(v.colorSpace)!==_t,(h!==v||d!==v.version||u!==i.toneMapping)&&(c.material.needsUpdate=!0,h=v,d=v.version,u=i.toneMapping),c.layers.enableAll(),x.unshift(c,c.geometry,c.material,0,0,null)):v&&v.isTexture&&(l===void 0&&(l=new it(new Yn(2,2),new It({name:"BackgroundMaterial",uniforms:Ea(mi.background.uniforms),vertexShader:mi.background.vertexShader,fragmentShader:mi.background.fragmentShader,side:ls,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),l.geometry.deleteAttribute("normal"),Object.defineProperty(l.material,"map",{get:function(){return this.uniforms.t2D.value}}),n.update(l)),l.material.uniforms.t2D.value=v,l.material.uniforms.backgroundIntensity.value=y.backgroundIntensity,l.material.toneMapped=st.getTransfer(v.colorSpace)!==_t,v.matrixAutoUpdate===!0&&v.updateMatrix(),l.material.uniforms.uvTransform.value.copy(v.matrix),(h!==v||d!==v.version||u!==i.toneMapping)&&(l.material.needsUpdate=!0,h=v,d=v.version,u=i.toneMapping),l.layers.enableAll(),x.unshift(l,l.geometry,l.material,0,0,null))}function m(x,y){x.getRGB(So,Am(i)),t.buffers.color.setClear(So.r,So.g,So.b,y,a)}function p(){c!==void 0&&(c.geometry.dispose(),c.material.dispose(),c=void 0),l!==void 0&&(l.geometry.dispose(),l.material.dispose(),l=void 0)}return{getClearColor:function(){return r},setClearColor:function(x,y=1){r.set(x),o=y,m(r,o)},getClearAlpha:function(){return o},setClearAlpha:function(x){o=x,m(r,o)},render:g,addToRenderList:b,dispose:p}}function ny(i,e){const t=i.getParameter(i.MAX_VERTEX_ATTRIBS),n={},s=u(null);let a=s,r=!1;function o(R,L,F,C,k){let z=!1;const H=d(R,C,F,L);a!==H&&(a=H,c(a.object)),z=f(R,C,F,k),z&&g(R,C,F,k),k!==null&&e.update(k,i.ELEMENT_ARRAY_BUFFER),(z||r)&&(r=!1,v(R,L,F,C),k!==null&&i.bindBuffer(i.ELEMENT_ARRAY_BUFFER,e.get(k).buffer))}function l(){return i.createVertexArray()}function c(R){return i.bindVertexArray(R)}function h(R){return i.deleteVertexArray(R)}function d(R,L,F,C){const k=C.wireframe===!0;let z=n[L.id];z===void 0&&(z={},n[L.id]=z);const H=R.isInstancedMesh===!0?R.id:0;let J=z[H];J===void 0&&(J={},z[H]=J);let G=J[F.id];G===void 0&&(G={},J[F.id]=G);let j=G[k];return j===void 0&&(j=u(l()),G[k]=j),j}function u(R){const L=[],F=[],C=[];for(let k=0;k<t;k++)L[k]=0,F[k]=0,C[k]=0;return{geometry:null,program:null,wireframe:!1,newAttributes:L,enabledAttributes:F,attributeDivisors:C,object:R,attributes:{},index:null}}function f(R,L,F,C){const k=a.attributes,z=L.attributes;let H=0;const J=F.getAttributes();for(const G in J)if(J[G].location>=0){const ee=k[G];let he=z[G];if(he===void 0&&(G==="instanceMatrix"&&R.instanceMatrix&&(he=R.instanceMatrix),G==="instanceColor"&&R.instanceColor&&(he=R.instanceColor)),ee===void 0||ee.attribute!==he||he&&ee.data!==he.data)return!0;H++}return a.attributesNum!==H||a.index!==C}function g(R,L,F,C){const k={},z=L.attributes;let H=0;const J=F.getAttributes();for(const G in J)if(J[G].location>=0){let ee=z[G];ee===void 0&&(G==="instanceMatrix"&&R.instanceMatrix&&(ee=R.instanceMatrix),G==="instanceColor"&&R.instanceColor&&(ee=R.instanceColor));const he={};he.attribute=ee,ee&&ee.data&&(he.data=ee.data),k[G]=he,H++}a.attributes=k,a.attributesNum=H,a.index=C}function b(){const R=a.newAttributes;for(let L=0,F=R.length;L<F;L++)R[L]=0}function m(R){p(R,0)}function p(R,L){const F=a.newAttributes,C=a.enabledAttributes,k=a.attributeDivisors;F[R]=1,C[R]===0&&(i.enableVertexAttribArray(R),C[R]=1),k[R]!==L&&(i.vertexAttribDivisor(R,L),k[R]=L)}function x(){const R=a.newAttributes,L=a.enabledAttributes;for(let F=0,C=L.length;F<C;F++)L[F]!==R[F]&&(i.disableVertexAttribArray(F),L[F]=0)}function y(R,L,F,C,k,z,H){H===!0?i.vertexAttribIPointer(R,L,F,k,z):i.vertexAttribPointer(R,L,F,C,k,z)}function v(R,L,F,C){b();const k=C.attributes,z=F.getAttributes(),H=L.defaultAttributeValues;for(const J in z){const G=z[J];if(G.location>=0){let j=k[J];if(j===void 0&&(J==="instanceMatrix"&&R.instanceMatrix&&(j=R.instanceMatrix),J==="instanceColor"&&R.instanceColor&&(j=R.instanceColor)),j!==void 0){const ee=j.normalized,he=j.itemSize,re=e.get(j);if(re===void 0)continue;const V=re.buffer,se=re.type,me=re.bytesPerElement,we=se===i.INT||se===i.UNSIGNED_INT||j.gpuType===rd;if(j.isInterleavedBufferAttribute){const le=j.data,_e=le.isInterleavedBuffer===!0?le.stride:le.itemSize,ne=j.offset;if(le.isInstancedInterleavedBuffer||le.isInstancedBufferAttribute){for(let ie=0;ie<G.locationSize;ie++)p(G.location+ie,le.meshPerAttribute);R.isInstancedMesh!==!0&&C._maxInstanceCount===void 0&&(C._maxInstanceCount=le.meshPerAttribute*le.count)}else for(let ie=0;ie<G.locationSize;ie++)m(G.location+ie);i.bindBuffer(i.ARRAY_BUFFER,V);for(let ie=0;ie<G.locationSize;ie++)y(G.location+ie,he/G.locationSize,se,ee,_e*me,(ne+he/G.locationSize*ie)*me,we)}else{if(j.isInstancedBufferAttribute){for(let le=0;le<G.locationSize;le++)p(G.location+le,j.meshPerAttribute);R.isInstancedMesh!==!0&&C._maxInstanceCount===void 0&&(C._maxInstanceCount=j.meshPerAttribute*j.count)}else for(let le=0;le<G.locationSize;le++)m(G.location+le);i.bindBuffer(i.ARRAY_BUFFER,V);for(let le=0;le<G.locationSize;le++)y(G.location+le,he/G.locationSize,se,ee,he*me,he/G.locationSize*le*me,we)}}else if(H!==void 0){const ee=H[J];if(ee!==void 0)switch(ee.length){case 2:i.vertexAttrib2fv(G.location,ee);break;case 3:i.vertexAttrib3fv(G.location,ee);break;case 4:i.vertexAttrib4fv(G.location,ee);break;default:i.vertexAttrib1fv(G.location,ee)}}}}x()}function S(){D();for(const R in n){const L=n[R];for(const F in L){const C=L[F];for(const k in C){const z=C[k];for(const H in z)h(z[H].object),delete z[H];delete C[k]}}delete n[R]}}function T(R){if(n[R.id]===void 0)return;const L=n[R.id];for(const F in L){const C=L[F];for(const k in C){const z=C[k];for(const H in z)h(z[H].object),delete z[H];delete C[k]}}delete n[R.id]}function _(R){for(const L in n){const F=n[L];for(const C in F){const k=F[C];if(k[R.id]===void 0)continue;const z=k[R.id];for(const H in z)h(z[H].object),delete z[H];delete k[R.id]}}}function M(R){for(const L in n){const F=n[L],C=R.isInstancedMesh===!0?R.id:0,k=F[C];if(k!==void 0){for(const z in k){const H=k[z];for(const J in H)h(H[J].object),delete H[J];delete k[z]}delete F[C],Object.keys(F).length===0&&delete n[L]}}}function D(){A(),r=!0,a!==s&&(a=s,c(a.object))}function A(){s.geometry=null,s.program=null,s.wireframe=!1}return{setup:o,reset:D,resetDefaultState:A,dispose:S,releaseStatesOfGeometry:T,releaseStatesOfObject:M,releaseStatesOfProgram:_,initAttributes:b,enableAttribute:m,disableUnusedAttributes:x}}function iy(i,e,t){let n;function s(l){n=l}function a(l,c){i.drawArrays(n,l,c),t.update(c,n,1)}function r(l,c,h){h!==0&&(i.drawArraysInstanced(n,l,c,h),t.update(c,n,h))}function o(l,c,h){if(h===0)return;e.get("WEBGL_multi_draw").multiDrawArraysWEBGL(n,l,0,c,0,h);let u=0;for(let f=0;f<h;f++)u+=c[f];t.update(u,n,1)}this.setMode=s,this.render=a,this.renderInstances=r,this.renderMultiDraw=o}function sy(i,e,t,n){let s;function a(){if(s!==void 0)return s;if(e.has("EXT_texture_filter_anisotropic")===!0){const _=e.get("EXT_texture_filter_anisotropic");s=i.getParameter(_.MAX_TEXTURE_MAX_ANISOTROPY_EXT)}else s=0;return s}function r(_){return!(_!==Xn&&n.convert(_)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_FORMAT))}function o(_){const M=_===jt&&(e.has("EXT_color_buffer_half_float")||e.has("EXT_color_buffer_float"));return!(_!==Mn&&_!==wn&&!M&&n.convert(_)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_TYPE))}function l(_){if(_==="highp"){if(i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.HIGH_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.HIGH_FLOAT).precision>0)return"highp";_="mediump"}return _==="mediump"&&i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.MEDIUM_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.MEDIUM_FLOAT).precision>0?"mediump":"lowp"}let c=t.precision!==void 0?t.precision:"highp";const h=l(c);h!==c&&(Ne("WebGLRenderer:",c,"not supported, using",h,"instead."),c=h);const d=t.reversedDepthBuffer===!0&&e.has("EXT_clip_control"),u=t.logarithmicDepthBuffer===!0&&d===!1;t.reversedDepthBuffer===!0&&d===!1&&Ne("WebGLRenderer: Unable to use reversed depth buffer due to missing EXT_clip_control extension. Fallback to default depth buffer."),t.logarithmicDepthBuffer===!0&&d===!0&&Ne("WebGLRenderer: Logarithmic depth buffer is ignored when reversed depth buffer is enabled.");const f=i.getParameter(i.MAX_TEXTURE_IMAGE_UNITS),g=i.getParameter(i.MAX_VERTEX_TEXTURE_IMAGE_UNITS),b=i.getParameter(i.MAX_TEXTURE_SIZE),m=i.getParameter(i.MAX_CUBE_MAP_TEXTURE_SIZE),p=i.getParameter(i.MAX_VERTEX_ATTRIBS),x=i.getParameter(i.MAX_VERTEX_UNIFORM_VECTORS),y=i.getParameter(i.MAX_VARYING_VECTORS),v=i.getParameter(i.MAX_FRAGMENT_UNIFORM_VECTORS),S=i.getParameter(i.MAX_SAMPLES),T=i.getParameter(i.SAMPLES);return{isWebGL2:!0,getMaxAnisotropy:a,getMaxPrecision:l,textureFormatReadable:r,textureTypeReadable:o,precision:c,logarithmicDepthBuffer:u,reversedDepthBuffer:d,maxTextures:f,maxVertexTextures:g,maxTextureSize:b,maxCubemapSize:m,maxAttributes:p,maxVertexUniforms:x,maxVaryings:y,maxFragmentUniforms:v,maxSamples:S,samples:T}}function ay(i){const e=this;let t=null,n=0,s=!1,a=!1;const r=new Bi,o=new Ye,l={value:null,needsUpdate:!1};this.uniform=l,this.numPlanes=0,this.numIntersection=0,this.init=function(d,u){const f=d.length!==0||u||n!==0||s;return s=u,n=d.length,f},this.beginShadows=function(){a=!0,h(null)},this.endShadows=function(){a=!1},this.setGlobalState=function(d,u){t=h(d,u,0)},this.setState=function(d,u,f){const g=d.clippingPlanes,b=d.clipIntersection,m=d.clipShadows,p=i.get(d);if(!s||g===null||g.length===0||a&&!m)a?h(null):c();else{const x=a?0:n,y=x*4;let v=p.clippingState||null;l.value=v,v=h(g,u,y,f);for(let S=0;S!==y;++S)v[S]=t[S];p.clippingState=v,this.numIntersection=b?this.numPlanes:0,this.numPlanes+=x}};function c(){l.value!==t&&(l.value=t,l.needsUpdate=n>0),e.numPlanes=n,e.numIntersection=0}function h(d,u,f,g){const b=d!==null?d.length:0;let m=null;if(b!==0){if(m=l.value,g!==!0||m===null){const p=f+b*4,x=u.matrixWorldInverse;o.getNormalMatrix(x),(m===null||m.length<p)&&(m=new Float32Array(p));for(let y=0,v=f;y!==b;++y,v+=4)r.copy(d[y]).applyMatrix4(x,o),r.normal.toArray(m,v),m[v+3]=r.constant}l.value=m,l.needsUpdate=!0}return e.numPlanes=b,e.numIntersection=0,m}}class Dd extends _n{constructor(e=1,t={}){super(e,e,t),this.isWebGLCubeRenderTarget=!0;const n={width:e,height:e,depth:1},s=[n,n,n,n,n,n];this.texture=new wm(s),this._setTextureOptions(t),this.texture.isRenderTargetTexture=!0}fromEquirectangularTexture(e,t){this.texture.type=t.type,this.texture.colorSpace=t.colorSpace,this.texture.generateMipmaps=t.generateMipmaps,this.texture.minFilter=t.minFilter,this.texture.magFilter=t.magFilter;const n={uniforms:{tEquirect:{value:null}},vertexShader:`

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
			`},s=new ri(5,5,5),a=new It({name:"CubemapFromEquirect",uniforms:Ea(n.uniforms),vertexShader:n.vertexShader,fragmentShader:n.fragmentShader,side:fn,blending:yn});a.uniforms.tEquirect.value=t;const r=new it(s,a),o=t.minFilter;return t.minFilter===si&&(t.minFilter=Nt),new Ih(1,10,this).update(e,r),t.minFilter=o,r.geometry.dispose(),r.material.dispose(),this}clear(e,t=!0,n=!0,s=!0){const a=e.getRenderTarget();for(let r=0;r<6;r++)e.setRenderTarget(this,r),e.clear(t,n,s);e.setRenderTarget(a)}}const bf=256,ry=3,oy=20,Fm=256,Um=16,ly=3,cy=new N,hy=new Ie;class hl{constructor(e){this._renderer=e,this._cubeSize=0,this._sourceTarget=null,this._cubeCamera=new Ih(1,10,null),this._boxMesh=new it(new ri(5,5,5),null),this._cubemapMaterial=null,this._equirectMaterial=null,this._blurMaterial=null,this._ggxMaterial=null,this._integrationMaterial=null}fromScene(e,t=0,n=.1,s=100,a={}){const{size:r=256,position:o=cy}=a,l=this._renderer;this._setSize(r);const c=this._allocateTarget(),h=this._getSourceTarget(!0);t>0&&(h.texture.mipmapsAutoUpdate=!1);const d=l.autoClear,u=l.autoClearColor,f=l.autoClearDepth,g=l.autoClearStencil,b=e.background;l.autoClear=!0,l.autoClearColor=!0,l.autoClearDepth=!0,l.autoClearStencil=!0,b===null&&(e.background=l.getClearColor(hy));const m=new Ih(n,s,h);return m.position.copy(o),m.update(l,e),l.autoClear=d,l.autoClearColor=u,l.autoClearDepth=f,l.autoClearStencil=g,e.background=b,t>0&&(h.texture.mipmapsAutoUpdate=!0,this._blur(c,t)),this._applyPMREM(c),c}fromEquirectangular(e,t=null){return this._fromTexture(e,t)}fromCubemap(e,t=null){return this._fromTexture(e,t)}compileCubemapShader(){this._cubemapMaterial===null&&(this._cubemapMaterial=xf(),this._compileMaterial(this._cubemapMaterial))}compileEquirectangularShader(){this._equirectMaterial===null&&(this._equirectMaterial=vf(),this._compileMaterial(this._equirectMaterial))}dispose(){this._sourceTarget!==null&&this._sourceTarget.dispose(),this._cubemapMaterial!==null&&this._cubemapMaterial.dispose(),this._equirectMaterial!==null&&this._equirectMaterial.dispose(),this._blurMaterial!==null&&this._blurMaterial.dispose(),this._ggxMaterial!==null&&this._ggxMaterial.dispose(),this._integrationMaterial!==null&&this._integrationMaterial.dispose(),this._boxMesh.geometry.dispose()}static lodToRoughness(e,t){return t>0?1-Math.sqrt(1-e/t):0}_setSize(e){this._cubeSize=Math.max(bf,dm(e))}_fromTexture(e,t){e.mapping===Ns||e.mapping===Mr?this._setSize(e.image.length===0?bf:e.image[0].width||e.image[0].image.width):this._setSize(e.image.width/4);const n=t||this._allocateTarget();return this._textureToCubemap(e),this._applyPMREM(n),n}_allocateTarget(){const e=this._cubeSize,t=_f(e,!1,!1),n=Math.log2(e)-ry;for(let s=0;s<=n;s++)t.texture.mipmaps.push({width:e>>s,height:e>>s});return t.texture.name="PMREM",t.texture.isPMREMTexture=!0,t}_getSourceTarget(e=!1){const t=this._cubeSize,n=this._sourceTarget;return(n===null||n.width!==t||e&&n.depthBuffer===!1)&&(n!==null&&n.dispose(),this._sourceTarget=_f(t,!0,e)),this._sourceTarget}_compileMaterial(e){this._boxMesh.material=e,this._renderer.compile(this._boxMesh,this._cubeCamera.children[0])}_renderCube(e,t,n){const s=this._boxMesh,a=this._cubeCamera;s.material=n,a.renderTarget=e,a.activeMipmapLevel=t;const r=e.width>>t;e.viewport.set(0,0,r,r),a.update(this._renderer,s),e.viewport.set(0,0,e.width,e.height)}_textureToCubemap(e){let t;e.mapping===Ns||e.mapping===Mr?(this._cubemapMaterial===null&&(this._cubemapMaterial=xf()),t=this._cubemapMaterial,t.uniforms.flipEnvMap.value=e.isRenderTargetTexture===!1?-1:1):(this._equirectMaterial===null&&(this._equirectMaterial=vf()),t=this._equirectMaterial),t.uniforms.envMap.value=e,this._renderCube(this._getSourceTarget(),0,t)}_applyPMREM(e){this._ggxMaterial===null&&(this._ggxMaterial=dy(),this._integrationMaterial=uy());const t=this._cubeSize,n=e.texture.mipmaps.length-1,s=this._ggxMaterial.uniforms;s.envMap.value=this._sourceTarget.texture;const a=this._integrationMaterial.uniforms;a.envMap.value=this._sourceTarget.texture,a.sourceLod.value=Math.log2(t/Um);for(let r=0;r<=n;r++){const o=hl.lodToRoughness(r,n);if(r>n-ly)a.roughness.value=o,this._renderCube(e,r,this._integrationMaterial);else{const l=o>0?Math.log2(t)+.5*Math.log2(6/(Fm*Math.pow(o,4)))+.5:0;s.roughness.value=o,s.lodBias.value=l,this._renderCube(e,r,this._ggxMaterial)}}}_blur(e,t){this._blurMaterial===null&&(this._blurMaterial=fy());const n=this._blurMaterial,s=n.uniforms,a=this._sourceTarget;s.sigma.value=Math.min(t,Math.PI)/Math.SQRT2,s.envMap.value=a.texture,this._renderCube(e,0,n),s.envMap.value=e.texture,this._renderCube(a,0,n)}}function _f(i,e,t){return new Dd(i,{minFilter:si,generateMipmaps:e,type:jt,colorSpace:En,depthBuffer:t})}function Vr(i,e,t){return new It({name:i,uniforms:e,vertexShader:Qe.cube_vert,fragmentShader:t,side:fn,blending:yn,depthTest:!1,depthWrite:!1})}function dy(){return Vr("PMREMGGXConvolution",{envMap:{value:null},roughness:{value:0},lodBias:{value:0}},`

		#define GGX_SAMPLES ${Fm}u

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
	`)}function uy(){return Vr("PMREMGGXIntegration",{envMap:{value:null},roughness:{value:0},sourceLod:{value:0},sourceSize:{value:Um}},`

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
	`)}function fy(){return Vr("PMREMSphericalGaussianBlur",{envMap:{value:null},sigma:{value:0}},`

		#define SAMPLES ${oy}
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
	`)}function vf(){return Vr("PMREMEquirectangularToCubemap",{envMap:{value:null}},`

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
	`)}function xf(){return Vr("PMREMCubemapToCubemap",{envMap:{value:null},flipEnvMap:{value:-1}},`

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float flipEnvMap;

		void main() {

			gl_FragColor = vec4( textureCube( envMap, vec3( flipEnvMap * vWorldDirection.x, vWorldDirection.yz ) ).rgb, 1.0 );

		}
	`)}function py(i){let e=new WeakMap,t=new WeakMap,n=null;function s(u,f=!1){return u==null?null:f?r(u):a(u)}function a(u){if(u&&u.isTexture){const f=u.mapping;if(f===Bo||f===zl)if(e.has(u)){const g=e.get(u).texture;return o(g,u.mapping)}else{const g=u.image;if(g&&g.height>0){const b=new Dd(g.height);return b.fromEquirectangularTexture(i,u),e.set(u,b),u.addEventListener("dispose",c),o(b.texture,u.mapping)}else return null}}return u}function r(u){if(u&&u.isTexture&&u.isPMREMTexture!==!0){const f=u.mapping,g=f===Bo||f===zl,b=f===Ns||f===Mr;if(g||b){let m=t.get(u);const p=m!==void 0?m.texture.pmremVersion:0;if(u.isRenderTargetTexture&&u.pmremVersion!==p)return n===null&&(n=new hl(i)),m=g?n.fromEquirectangular(u,m):n.fromCubemap(u,m),m.texture.pmremVersion=u.pmremVersion,t.set(u,m),m.texture;if(m!==void 0)return m.texture;{const x=u.image;return g&&x&&x.height>0||b&&x&&l(x)?(n===null&&(n=new hl(i)),m=g?n.fromEquirectangular(u):n.fromCubemap(u),m.texture.pmremVersion=u.pmremVersion,t.set(u,m),u.addEventListener("dispose",h),m.texture):null}}}return u}function o(u,f){return f===Bo?u.mapping=Ns:f===zl&&(u.mapping=Mr),u}function l(u){let f=0;const g=6;for(let b=0;b<g;b++)u[b]!==void 0&&f++;return f===g}function c(u){const f=u.target;f.removeEventListener("dispose",c);const g=e.get(f);g!==void 0&&(e.delete(f),g.dispose())}function h(u){const f=u.target;f.removeEventListener("dispose",h);const g=t.get(f);g!==void 0&&(t.delete(f),g.dispose())}function d(){e=new WeakMap,t=new WeakMap,n!==null&&(n.dispose(),n=null)}return{get:s,dispose:d}}function my(i){const e={};function t(n){if(e[n]!==void 0)return e[n];const s=i.getExtension(n);return e[n]=s,s}return{has:function(n){return t(n)!==null},init:function(){t("EXT_color_buffer_float"),t("WEBGL_clip_cull_distance"),t("OES_texture_float_linear"),t("EXT_color_buffer_half_float"),t("WEBGL_multisampled_render_to_texture"),t("WEBGL_render_shared_exponent")},get:function(n){const s=t(n);return s===null&&ma("WebGLRenderer: "+n+" extension not supported."),s}}}function gy(i,e,t,n){const s={},a=new WeakMap,r=new FinalizationRegistry(g=>delete s[g]);function o(g){l(g.target)}function l(g){g.index!==null&&e.remove(g.index);for(const m in g.attributes)e.remove(g.attributes[m]);g.removeEventListener("dispose",o),delete s[g.id],r.unregister(g);const b=a.get(g);b&&(e.remove(b),a.delete(g)),n.releaseStatesOfGeometry(g),g.isInstancedBufferGeometry===!0&&delete g._maxInstanceCount,t.memory.geometries--}function c(g,b){return s[b.id]!==void 0||(b.addEventListener("dispose",o),s[b.id]=new WeakRef(b),r.register(b,b.id,b),t.memory.geometries++),b}function h(g){const b=g.attributes;for(const m in b)e.update(b[m],i.ARRAY_BUFFER)}function d(g){const b=g.index,m=g.attributes.position;let p=0;if(m===void 0)return;const x=b!==null?b.array.length:m.array.length/3-1,y=m.count>=65535?mm:pm,v=new y(Math.ceil(x/3)*6,1),S=v.array;if(b!==null){const _=b.array;p=b.version;for(let M=0,D=0;M<x;M+=3){const A=_[M+0],R=_[M+1],L=_[M+2];S[D++]=A,S[D++]=R,S[D++]=R,S[D++]=L,S[D++]=L,S[D++]=A}}else{p=m.version;for(let _=0,M=0;_<x;_+=3){const D=_+0,A=_+1,R=_+2;S[M++]=D,S[M++]=A,S[M++]=A,S[M++]=R,S[M++]=R,S[M++]=D}}v.version=p;const T=a.get(g);T&&e.remove(T),a.set(g,v)}function u(g){const b=a.get(g);if(b){const m=g.index;m!==null&&b.version<m.version&&d(g)}else d(g);return a.get(g)}function f(){for(const g in s){const b=s[g].deref();b!==void 0&&l(b)}}return{get:c,update:h,getWireframeAttribute:u,dispose:f}}function by(i,e,t){let n;function s(d){n=d}let a,r;function o(d){a=d.type,r=d.bytesPerElement}function l(d,u){i.drawElements(n,u,a,d*r),t.update(u,n,1)}function c(d,u,f){f!==0&&(i.drawElementsInstanced(n,u,a,d*r,f),t.update(u,n,f))}function h(d,u,f){if(f===0)return;e.get("WEBGL_multi_draw").multiDrawElementsWEBGL(n,u,0,a,d,0,f);let b=0;for(let m=0;m<f;m++)b+=u[m];t.update(b,n,1)}this.setMode=s,this.setIndex=o,this.render=l,this.renderInstances=c,this.renderMultiDraw=h}function _y(i){const e={geometries:0,textures:0},t={frame:0,calls:0,triangles:0,points:0,lines:0};function n(a,r,o){switch(t.calls++,r){case i.TRIANGLES:t.triangles+=o*(a/3);break;case i.LINES:t.lines+=o*(a/2);break;case i.LINE_STRIP:t.lines+=o*(a-1);break;case i.LINE_LOOP:t.lines+=o*a;break;case i.POINTS:t.points+=o*a;break;default:We("WebGLInfo: Unknown draw mode:",r);break}}function s(){t.calls=0,t.triangles=0,t.points=0,t.lines=0}return{memory:e,render:t,programs:null,autoReset:!0,reset:s,update:n}}function vy(i,e,t){const n=new WeakMap,s=new Tt;function a(r,o,l){const c=r.morphTargetInfluences,h=o.morphAttributes.position||o.morphAttributes.normal||o.morphAttributes.color,d=h!==void 0?h.length:0;let u=n.get(o);if(u===void 0||u.count!==d){let D=function(){_.dispose(),n.delete(o),o.removeEventListener("dispose",D)};u!==void 0&&u.texture.dispose();const f=o.morphAttributes.position!==void 0,g=o.morphAttributes.normal!==void 0,b=o.morphAttributes.color!==void 0,m=o.morphAttributes.position||[],p=o.morphAttributes.normal||[],x=o.morphAttributes.color||[];let y=0;f===!0&&(y=1),g===!0&&(y=2),b===!0&&(y=3);let v=o.attributes.position.count*y,S=1;v>e.maxTextureSize&&(S=Math.ceil(v/e.maxTextureSize),v=e.maxTextureSize);const T=new Float32Array(v*S*4*d),_=new um(T,v,S,d);_.type=wn,_.needsUpdate=!0;const M=y*4;for(let A=0;A<d;A++){const R=m[A],L=p[A],F=x[A],C=v*S*4*A;for(let k=0;k<R.count;k++){const z=k*M;f===!0&&(s.fromBufferAttribute(R,k),T[C+z+0]=s.x,T[C+z+1]=s.y,T[C+z+2]=s.z,T[C+z+3]=0),g===!0&&(s.fromBufferAttribute(L,k),T[C+z+4]=s.x,T[C+z+5]=s.y,T[C+z+6]=s.z,T[C+z+7]=0),b===!0&&(s.fromBufferAttribute(F,k),T[C+z+8]=s.x,T[C+z+9]=s.y,T[C+z+10]=s.z,T[C+z+11]=F.itemSize===4?s.w:1)}}u={count:d,texture:_,size:new Ee(v,S)},n.set(o,u),o.addEventListener("dispose",D)}if(r.isInstancedMesh===!0&&r.morphTexture!==null)l.getUniforms().setValue(i,"morphTexture",r.morphTexture,t);else{let f=0;for(let b=0;b<c.length;b++)f+=c[b];const g=o.morphTargetsRelative?1:1-f;l.getUniforms().setValue(i,"morphTargetBaseInfluence",g),l.getUniforms().setValue(i,"morphTargetInfluences",c)}l.getUniforms().setValue(i,"morphTargetsTexture",u.texture,t),l.getUniforms().setValue(i,"morphTargetsTextureSize",u.size)}return{update:a}}function xy(i,e,t,n,s){let a=new WeakMap;function r(c){const h=s.render.frame,d=c.geometry,u=e.get(c,d);if(a.get(u)!==h&&(e.update(u),a.set(u,h)),c.isInstancedMesh&&(c.hasEventListener("dispose",l)===!1&&c.addEventListener("dispose",l),a.get(c)!==h&&(t.update(c.instanceMatrix,i.ARRAY_BUFFER),c.instanceColor!==null&&t.update(c.instanceColor,i.ARRAY_BUFFER),a.set(c,h))),c.isSkinnedMesh){const f=c.skeleton;a.get(f)!==h&&(f.update(),a.set(f,h))}return u}function o(){a=new WeakMap}function l(c){const h=c.target;h.removeEventListener("dispose",l),n.releaseStatesOfObject(h),t.remove(h.instanceMatrix),h.instanceColor!==null&&t.remove(h.instanceColor)}return{update:r,dispose:o}}const yy={[Xp]:"LINEAR_TONE_MAPPING",[jp]:"REINHARD_TONE_MAPPING",[Kp]:"CINEON_TONE_MAPPING",[Sl]:"ACES_FILMIC_TONE_MAPPING",[ad]:"AGX_TONE_MAPPING",[Yp]:"NEUTRAL_TONE_MAPPING",[$p]:"CUSTOM_TONE_MAPPING"};function Sy(i,e,t,n,s,a){const r=new _n(e,t,{type:i,depthBuffer:s,stencilBuffer:a,samples:n?4:0,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,resolveDepthBuffer:!1,resolveStencilBuffer:!1});let o=null,l=null,c=null;const h=new Yt;h.setAttribute("position",new xt([-1,3,0,-1,-1,0,3,-1,0],3)),h.setAttribute("uv",new xt([0,2,0,0,2,0],2));const d=new Ub({uniforms:{tDiffuse:{value:null}},vertexShader:`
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
			}`,depthTest:!1,depthWrite:!1}),u=new it(h,d),f=new Al(-1,1,1,-1,0,1);let g=null,b=null,m=!1,p,x=null,y=[],v=!1;this.setSize=function(S,T){r.setSize(S,T),o!==null&&o.setSize(S,T),l!==null&&l.setSize(S,T);for(let _=0;_<y.length;_++){const M=y[_];M.setSize&&M.setSize(S,T)}},this.setEffects=function(S){y=S,v=y.length>0&&y[0].isRenderPass===!0;const T=r.width,_=r.height;y.length>0&&o===null&&(o=new _n(T,_,{type:jt,depthBuffer:!1,stencilBuffer:!1}),l=new _n(T,_,{type:jt,depthBuffer:!1,stencilBuffer:!1}));const M=s===!0&&y.some(D=>D.needsDepthTexture===!0);M!==(r.depthTexture!==null)&&(M===!0&&c===null&&(c=new ks(T,_),a===!0&&(c.format=Hi,c.type=Fs)),r.dispose(),r.depthTexture=M?c:null,r.resolveDepthBuffer=M,r.storeMultisampledDepthBuffer=M);for(let D=0;D<y.length;D++){const A=y[D];A.setSize&&A.setSize(T,_),M&&A.needsDepthTexture===!0&&A.setDepthTexture&&A.setDepthTexture(c)}},this.begin=function(S,T){if(m||S.toneMapping===qi&&y.length===0)return!1;if(x=T,T!==null){const _=T.width,M=T.height;(r.width!==_||r.height!==M)&&this.setSize(_,M)}return v===!1&&S.setRenderTarget(r),p=S.toneMapping,S.toneMapping=qi,!0},this.hasRenderPass=function(){return v},this.end=function(S,T){S.toneMapping=p,m=!0;let _=r,M=o;for(let D=0;D<y.length;D++){const A=y[D];A.enabled!==!1&&(A.render(S,M,_,T),A.needsSwap!==!1&&(_=M,M=M===o?l:o))}if(g!==S.outputColorSpace||b!==S.toneMapping){g=S.outputColorSpace,b=S.toneMapping,d.defines={},st.getTransfer(g)===_t&&(d.defines.SRGB_TRANSFER="");const D=yy[b];D&&(d.defines[D]=""),d.needsUpdate=!0}d.uniforms.tDiffuse.value=_.texture,S.setRenderTarget(x),S.render(u,f),x=null,m=!1},this.isCompositing=function(){return m},this.dispose=function(){r.dispose(),o!==null&&o.dispose(),l!==null&&l.dispose(),h.dispose(),d.dispose()}}const Om=new Bt,km=new ks(1,1),Bm=new Tm(1),zm=new um,Gm=new rb,Hm=new wm,yf=[],Sf=[],Mf=new Float32Array(16),wf=new Float32Array(9),Tf=new Float32Array(4);function Na(i,e,t){const n=i[0];if(n<=0||n>0)return i;const s=e*t;let a=yf[s];if(a===void 0&&(a=new Float32Array(s),yf[s]=a),e!==0){n.toArray(a,0);for(let r=1,o=0;r!==e;++r)o+=t,i[r].toArray(a,o)}return a}function Kt(i,e){if(i.length!==e.length)return!1;for(let t=0,n=i.length;t<n;t++)if(i[t]!==e[t])return!1;return!0}function $t(i,e){for(let t=0,n=e.length;t<n;t++)i[t]=e[t]}function Rl(i,e){let t=Sf[e];t===void 0&&(t=new Int32Array(e),Sf[e]=t);for(let n=0;n!==e;++n)t[n]=i.allocateTextureUnit();return t}function My(i,e){const t=this.cache;t[0]!==e&&(i.uniform1f(this.addr,e),t[0]=e)}function wy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2f(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2fv(this.addr,e),$t(t,e)}}function Ty(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3f(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else if(e.r!==void 0)(t[0]!==e.r||t[1]!==e.g||t[2]!==e.b)&&(i.uniform3f(this.addr,e.r,e.g,e.b),t[0]=e.r,t[1]=e.g,t[2]=e.b);else{if(Kt(t,e))return;i.uniform3fv(this.addr,e),$t(t,e)}}function Ey(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4f(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4fv(this.addr,e),$t(t,e)}}function Ay(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix2fv(this.addr,!1,e),$t(t,e)}else{if(Kt(t,n))return;Tf.set(n),i.uniformMatrix2fv(this.addr,!1,Tf),$t(t,n)}}function Ry(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix3fv(this.addr,!1,e),$t(t,e)}else{if(Kt(t,n))return;wf.set(n),i.uniformMatrix3fv(this.addr,!1,wf),$t(t,n)}}function Cy(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix4fv(this.addr,!1,e),$t(t,e)}else{if(Kt(t,n))return;Mf.set(n),i.uniformMatrix4fv(this.addr,!1,Mf),$t(t,n)}}function Py(i,e){const t=this.cache;t[0]!==e&&(i.uniform1i(this.addr,e),t[0]=e)}function Dy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2i(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2iv(this.addr,e),$t(t,e)}}function Ly(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3i(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Kt(t,e))return;i.uniform3iv(this.addr,e),$t(t,e)}}function Iy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4i(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4iv(this.addr,e),$t(t,e)}}function Ny(i,e){const t=this.cache;t[0]!==e&&(i.uniform1ui(this.addr,e),t[0]=e)}function Fy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2ui(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2uiv(this.addr,e),$t(t,e)}}function Uy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3ui(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Kt(t,e))return;i.uniform3uiv(this.addr,e),$t(t,e)}}function Oy(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4ui(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4uiv(this.addr,e),$t(t,e)}}function Cl(i){return i.version===0&&(i.compareFunction=lm,i.needsUpdate=!0),i}function ky(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let a;this.type===i.SAMPLER_2D_SHADOW?a=Cl(km):a=Om,t.setTexture2D(e||a,s)}function By(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture3D(e||Gm,s)}function zy(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let a;this.type===i.SAMPLER_CUBE_SHADOW?a=Cl(Bm):a=Hm,t.setTextureCube(e||a,s)}function Gy(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture2DArray(e||zm,s)}function Hy(i){switch(i){case 5126:return My;case 35664:return wy;case 35665:return Ty;case 35666:return Ey;case 35674:return Ay;case 35675:return Ry;case 35676:return Cy;case 5124:case 35670:return Py;case 35667:case 35671:return Dy;case 35668:case 35672:return Ly;case 35669:case 35673:return Iy;case 5125:return Ny;case 36294:return Fy;case 36295:return Uy;case 36296:return Oy;case 35678:case 36198:case 36298:case 36306:case 35682:return ky;case 35679:case 36299:case 36307:return By;case 35680:case 36300:case 36308:case 36293:return zy;case 36289:case 36303:case 36311:case 36292:return Gy}}function Vy(i,e){i.uniform1fv(this.addr,e)}function Wy(i,e){const t=Na(e,this.size,2);i.uniform2fv(this.addr,t)}function qy(i,e){const t=Na(e,this.size,3);i.uniform3fv(this.addr,t)}function Xy(i,e){const t=Na(e,this.size,4);i.uniform4fv(this.addr,t)}function jy(i,e){const t=Na(e,this.size,4);i.uniformMatrix2fv(this.addr,!1,t)}function Ky(i,e){const t=Na(e,this.size,9);i.uniformMatrix3fv(this.addr,!1,t)}function $y(i,e){const t=Na(e,this.size,16);i.uniformMatrix4fv(this.addr,!1,t)}function Yy(i,e){i.uniform1iv(this.addr,e)}function Jy(i,e){i.uniform2iv(this.addr,e)}function Zy(i,e){i.uniform3iv(this.addr,e)}function Qy(i,e){i.uniform4iv(this.addr,e)}function eS(i,e){i.uniform1uiv(this.addr,e)}function tS(i,e){i.uniform2uiv(this.addr,e)}function nS(i,e){i.uniform3uiv(this.addr,e)}function iS(i,e){i.uniform4uiv(this.addr,e)}function sS(i,e,t){const n=this.cache,s=e.length,a=Rl(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),$t(n,a));let r;this.type===i.SAMPLER_2D_SHADOW?r=Cl(km):r=Om;for(let o=0;o!==s;++o)t.setTexture2D(e[o]||r,a[o])}function aS(i,e,t){const n=this.cache,s=e.length,a=Rl(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),$t(n,a));for(let r=0;r!==s;++r)t.setTexture3D(e[r]||Gm,a[r])}function rS(i,e,t){const n=this.cache,s=e.length,a=Rl(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),$t(n,a));let r;this.type===i.SAMPLER_CUBE_SHADOW?r=Cl(Bm):r=Hm;for(let o=0;o!==s;++o)t.setTextureCube(e[o]||r,a[o])}function oS(i,e,t){const n=this.cache,s=e.length,a=Rl(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),$t(n,a));for(let r=0;r!==s;++r)t.setTexture2DArray(e[r]||zm,a[r])}function lS(i){switch(i){case 5126:return Vy;case 35664:return Wy;case 35665:return qy;case 35666:return Xy;case 35674:return jy;case 35675:return Ky;case 35676:return $y;case 5124:case 35670:return Yy;case 35667:case 35671:return Jy;case 35668:case 35672:return Zy;case 35669:case 35673:return Qy;case 5125:return eS;case 36294:return tS;case 36295:return nS;case 36296:return iS;case 35678:case 36198:case 36298:case 36306:case 35682:return sS;case 35679:case 36299:case 36307:return aS;case 35680:case 36300:case 36308:case 36293:return rS;case 36289:case 36303:case 36311:case 36292:return oS}}class cS{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.setValue=Hy(t.type)}}class hS{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.size=t.size,this.setValue=lS(t.type)}}class dS{constructor(e){this.id=e,this.seq=[],this.map={}}setValue(e,t,n){const s=this.seq;for(let a=0,r=s.length;a!==r;++a){const o=s[a];o.setValue(e,t[o.id],n)}}}const mc=/(\w+)(\])?(\[|\.)?/g;function Ef(i,e){i.seq.push(e),i.map[e.id]=e}function uS(i,e,t){const n=i.name,s=n.length;for(mc.lastIndex=0;;){const a=mc.exec(n),r=mc.lastIndex;let o=a[1];const l=a[2]==="]",c=a[3];if(l&&(o=o|0),c===void 0||c==="["&&r+2===s){Ef(t,c===void 0?new cS(o,i,e):new hS(o,i,e));break}else{let d=t.map[o];d===void 0&&(d=new dS(o),Ef(t,d)),t=d}}}class qo{constructor(e,t){this.seq=[],this.map={};const n=e.getProgramParameter(t,e.ACTIVE_UNIFORMS);for(let r=0;r<n;++r){const o=e.getActiveUniform(t,r),l=e.getUniformLocation(t,o.name);uS(o,l,this)}const s=[],a=[];for(const r of this.seq)r.type===e.SAMPLER_2D_SHADOW||r.type===e.SAMPLER_CUBE_SHADOW||r.type===e.SAMPLER_2D_ARRAY_SHADOW?s.push(r):a.push(r);s.length>0&&(this.seq=s.concat(a))}setValue(e,t,n,s){const a=this.map[t];a!==void 0&&a.setValue(e,n,s)}setOptional(e,t,n){const s=t[n];s!==void 0&&this.setValue(e,n,s)}static upload(e,t,n,s){for(let a=0,r=t.length;a!==r;++a){const o=t[a],l=n[o.id];l.needsUpdate!==!1&&o.setValue(e,l.value,s)}}static seqWithValue(e,t){const n=[];for(let s=0,a=e.length;s!==a;++s){const r=e[s];r.id in t&&n.push(r)}return n}}function Af(i,e,t){const n=i.createShader(e);return i.shaderSource(n,t),i.compileShader(n),n}const fS=37297;let pS=0;function mS(i,e){const t=i.split(`
`),n=[],s=Math.max(e-6,0),a=Math.min(e+6,t.length);for(let r=s;r<a;r++){const o=r+1;n.push(`${o===e?">":" "} ${o}: ${t[r]}`)}return n.join(`
`)}const Rf=new Ye;function gS(i){st._getMatrix(Rf,st.workingColorSpace,i);const e=`mat3( ${Rf.elements.map(t=>t.toFixed(4))} )`;switch(st.getTransfer(i)){case sl:return[e,"LinearTransferOETF"];case _t:return[e,"sRGBTransferOETF"];default:return Ne("WebGLProgram: Unsupported color space: ",i),[e,"LinearTransferOETF"]}}function Cf(i,e,t){const n=i.getShaderParameter(e,i.COMPILE_STATUS),a=(i.getShaderInfoLog(e)||"").trim();if(n&&a==="")return"";const r=/ERROR: 0:(\d+)/.exec(a);if(r){const o=parseInt(r[1]);return t.toUpperCase()+`

`+a+`

`+mS(i.getShaderSource(e),o)}else return a}function bS(i,e){const t=gS(e);return[`vec4 ${i}( vec4 value ) {`,`	return ${t[1]}( vec4( ${t[0]} * value.rgb, value.a ) );`,"}"].join(`
`)}const _S={[Xp]:"Linear",[jp]:"Reinhard",[Kp]:"Cineon",[Sl]:"ACESFilmic",[ad]:"AgX",[Yp]:"Neutral",[$p]:"Custom"};function vS(i,e){const t=_S[e];return t===void 0?(Ne("WebGLProgram: Unsupported toneMapping:",e),"vec3 "+i+"( vec3 color ) { return LinearToneMapping( color ); }"):"vec3 "+i+"( vec3 color ) { return "+t+"ToneMapping( color ); }"}const Mo=new N;function xS(){st.getLuminanceCoefficients(Mo);const i=Mo.x.toFixed(4),e=Mo.y.toFixed(4),t=Mo.z.toFixed(4);return["float luminance( const in vec3 rgb ) {",`	const vec3 weights = vec3( ${i}, ${e}, ${t} );`,"	return dot( weights, rgb );","}"].join(`
`)}function yS(i){return[i.extensionClipCullDistance?"#extension GL_ANGLE_clip_cull_distance : require":"",i.extensionMultiDraw?"#extension GL_ANGLE_multi_draw : require":""].filter(rr).join(`
`)}function SS(i){const e=[];for(const t in i){const n=i[t];n!==!1&&e.push("#define "+t+" "+n)}return e.join(`
`)}function MS(i,e){const t={},n=i.getProgramParameter(e,i.ACTIVE_ATTRIBUTES);for(let s=0;s<n;s++){const a=i.getActiveAttrib(e,s),r=a.name;let o=1;a.type===i.FLOAT_MAT2&&(o=2),a.type===i.FLOAT_MAT3&&(o=3),a.type===i.FLOAT_MAT4&&(o=4),t[r]={type:a.type,location:i.getAttribLocation(e,r),locationSize:o}}return t}function rr(i){return i!==""}function Pf(i,e){const t=e.numSpotLightShadows+e.numSpotLightMaps-e.numSpotLightShadowsWithMaps;return i.replace(/NUM_SUN_LIGHTS/g,e.numSunLights).replace(/NUM_DIR_LIGHTS/g,e.numDirLights).replace(/NUM_SPOT_LIGHTS/g,e.numSpotLights).replace(/NUM_SPOT_LIGHT_MAPS/g,e.numSpotLightMaps).replace(/NUM_SPOT_LIGHT_COORDS/g,t).replace(/NUM_RECT_AREA_LIGHTS/g,e.numRectAreaLights).replace(/NUM_POINT_LIGHTS/g,e.numPointLights).replace(/NUM_HEMI_LIGHTS/g,e.numHemiLights).replace(/NUM_SUN_LIGHT_SHADOWS/g,e.numSunLightShadows).replace(/NUM_DIR_LIGHT_SHADOWS/g,e.numDirLightShadows).replace(/NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS/g,e.numSpotLightShadowsWithMaps).replace(/NUM_SPOT_LIGHT_SHADOWS/g,e.numSpotLightShadows).replace(/NUM_POINT_LIGHT_SHADOWS/g,e.numPointLightShadows).replace(/NUM_LIGHT_PROBE_GRIDS/g,e.numLightProbeGrids)}function Df(i,e){return i.replace(/NUM_CLIPPING_PLANES/g,e.numClippingPlanes).replace(/UNION_CLIPPING_PLANES/g,e.numClippingPlanes-e.numClipIntersection)}const wS=/^[ \t]*#include +<([\w\d./]+)>/gm;function Fh(i){return i.replace(wS,TS)}function TS(i,e){const t=Qe[e];if(t===void 0)throw new Error("THREE.WebGLProgram: Can not resolve #include <"+e+">");return Fh(t)}const ES=/#pragma unroll_loop_start\s+for\s*\(\s*int\s+i\s*=\s*(\d+)\s*;\s*i\s*<\s*(\d+)\s*;\s*i\s*\+\+\s*\)\s*{([\s\S]+?)}\s+#pragma unroll_loop_end/g;function Lf(i){return i.replace(ES,AS)}function AS(i,e,t,n){let s="";for(let a=parseInt(e);a<parseInt(t);a++)s+=n.replace(/\[\s*i\s*\]/g,"[ "+a+" ]").replace(/UNROLLED_LOOP_INDEX/g,a);return s}function If(i){let e=`precision ${i.precision} float;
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
#define LOW_PRECISION`),e}const RS={[ur]:"SHADOWMAP_TYPE_PCF",[nr]:"SHADOWMAP_TYPE_VSM"};function CS(i){return RS[i.shadowMapType]||"SHADOWMAP_TYPE_BASIC"}const PS={[Mr]:"ENVMAP_MODE_REFRACTION"};function DS(i){return i.envMap===!1?"ENVMAP_MODE_REFLECTION":PS[i.envMapMode]||"ENVMAP_MODE_REFLECTION"}const LS={[qp]:"ENVMAP_BLENDING_MULTIPLY",[S1]:"ENVMAP_BLENDING_MIX",[M1]:"ENVMAP_BLENDING_ADD"};function IS(i){return i.envMap===!1?"ENVMAP_BLENDING_NONE":LS[i.combine]||"ENVMAP_BLENDING_NONE"}function NS(i,e,t,n){const s=i.getContext(),a=t.defines;let r=t.vertexShader,o=t.fragmentShader;const l=CS(t),c=t.envMapPMREM===!0?"ENVMAP_TYPE_PMREM":"ENVMAP_TYPE_CUBE",h=DS(t),d=IS(t),u=yS(t),f=SS(a),g=s.createProgram();let b,m,p=t.glslVersion?"#version "+t.glslVersion+`
`:"";t.isRawShaderMaterial?(b=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(rr).join(`
`),b.length>0&&(b+=`
`),m=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(rr).join(`
`),m.length>0&&(m+=`
`)):(b=[If(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.extensionClipCullDistance?"#define USE_CLIP_DISTANCE":"",t.batching?"#define USE_BATCHING":"",t.batchingColor?"#define USE_BATCHING_COLOR":"",t.instancing?"#define USE_INSTANCING":"",t.instancingColor?"#define USE_INSTANCING_COLOR":"",t.instancingMorph?"#define USE_INSTANCING_MORPH":"",t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.map?"#define USE_MAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+h:"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.displacementMap?"#define USE_DISPLACEMENTMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.mapUv?"#define MAP_UV "+t.mapUv:"",t.alphaMapUv?"#define ALPHAMAP_UV "+t.alphaMapUv:"",t.lightMapUv?"#define LIGHTMAP_UV "+t.lightMapUv:"",t.aoMapUv?"#define AOMAP_UV "+t.aoMapUv:"",t.emissiveMapUv?"#define EMISSIVEMAP_UV "+t.emissiveMapUv:"",t.bumpMapUv?"#define BUMPMAP_UV "+t.bumpMapUv:"",t.normalMapUv?"#define NORMALMAP_UV "+t.normalMapUv:"",t.displacementMapUv?"#define DISPLACEMENTMAP_UV "+t.displacementMapUv:"",t.metalnessMapUv?"#define METALNESSMAP_UV "+t.metalnessMapUv:"",t.roughnessMapUv?"#define ROUGHNESSMAP_UV "+t.roughnessMapUv:"",t.anisotropyMapUv?"#define ANISOTROPYMAP_UV "+t.anisotropyMapUv:"",t.clearcoatMapUv?"#define CLEARCOATMAP_UV "+t.clearcoatMapUv:"",t.clearcoatNormalMapUv?"#define CLEARCOAT_NORMALMAP_UV "+t.clearcoatNormalMapUv:"",t.clearcoatRoughnessMapUv?"#define CLEARCOAT_ROUGHNESSMAP_UV "+t.clearcoatRoughnessMapUv:"",t.diffuseRoughnessMapUv?"#define DIFFUSE_ROUGHNESSMAP_UV "+t.diffuseRoughnessMapUv:"",t.iridescenceMapUv?"#define IRIDESCENCEMAP_UV "+t.iridescenceMapUv:"",t.iridescenceThicknessMapUv?"#define IRIDESCENCE_THICKNESSMAP_UV "+t.iridescenceThicknessMapUv:"",t.sheenColorMapUv?"#define SHEEN_COLORMAP_UV "+t.sheenColorMapUv:"",t.sheenRoughnessMapUv?"#define SHEEN_ROUGHNESSMAP_UV "+t.sheenRoughnessMapUv:"",t.specularMapUv?"#define SPECULARMAP_UV "+t.specularMapUv:"",t.specularColorMapUv?"#define SPECULAR_COLORMAP_UV "+t.specularColorMapUv:"",t.specularIntensityMapUv?"#define SPECULAR_INTENSITYMAP_UV "+t.specularIntensityMapUv:"",t.transmissionMapUv?"#define TRANSMISSIONMAP_UV "+t.transmissionMapUv:"",t.thicknessMapUv?"#define THICKNESSMAP_UV "+t.thicknessMapUv:"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexNormals?"#define HAS_NORMAL":"",t.vertexColors?"#define USE_COLOR":"",t.vertexAlphas?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.flatShading?"#define FLAT_SHADED":"",t.skinning?"#define USE_SKINNING":"",t.morphTargets?"#define USE_MORPHTARGETS":"",t.morphNormals&&t.flatShading===!1?"#define USE_MORPHNORMALS":"",t.morphColors?"#define USE_MORPHCOLORS":"",t.morphTargetsCount>0?"#define MORPHTARGETS_TEXTURE_STRIDE "+t.morphTextureStride:"",t.morphTargetsCount>0?"#define MORPHTARGETS_COUNT "+t.morphTargetsCount:"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.sizeAttenuation?"#define USE_SIZEATTENUATION":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 modelMatrix;","uniform mat4 modelViewMatrix;","uniform mat4 projectionMatrix;","uniform mat4 viewMatrix;","uniform mat3 normalMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;","#ifdef USE_INSTANCING","	attribute mat4 instanceMatrix;","#endif","#ifdef USE_INSTANCING_COLOR","	attribute vec3 instanceColor;","#endif","#ifdef USE_INSTANCING_MORPH","	uniform sampler2D morphTexture;","#endif","attribute vec3 position;","attribute vec3 normal;","attribute vec2 uv;","#ifdef USE_UV1","	attribute vec2 uv1;","#endif","#ifdef USE_UV2","	attribute vec2 uv2;","#endif","#ifdef USE_UV3","	attribute vec2 uv3;","#endif","#ifdef USE_TANGENT","	attribute vec4 tangent;","#endif","#if defined( USE_COLOR_ALPHA )","	attribute vec4 color;","#elif defined( USE_COLOR )","	attribute vec3 color;","#endif","#ifdef USE_SKINNING","	attribute vec4 skinIndex;","	attribute vec4 skinWeight;","#endif",`
`].filter(rr).join(`
`),m=[If(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.alphaToCoverage?"#define ALPHA_TO_COVERAGE":"",t.map?"#define USE_MAP":"",t.matcap?"#define USE_MATCAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+c:"",t.envMap?"#define "+h:"",t.envMap?"#define "+d:"",t.envMapPMREM?"#define ENVMAP_MAX_LOD "+t.envMapMaxLod+".0":"",t.envMapPMREM?"#define ENVMAP_SIZE "+t.envMapSize+".0":"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.packedNormalMap?"#define USE_PACKED_NORMALMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoat?"#define USE_CLEARCOAT":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughness?"#define USE_DIFFUSE_ROUGHNESS":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.dispersion?"#define USE_DISPERSION":"",t.retroreflection?"#define USE_RETROREFLECTION":"",t.iridescence?"#define USE_IRIDESCENCE":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaTest?"#define USE_ALPHATEST":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.sheen?"#define USE_SHEEN":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexColors||t.instancingColor?"#define USE_COLOR":"",t.vertexAlphas||t.batchingColor?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.gradientMap?"#define USE_GRADIENTMAP":"",t.flatShading?"#define FLAT_SHADED":"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.premultipliedAlpha?"#define PREMULTIPLIED_ALPHA":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.decodeVideoTexture?"#define DECODE_VIDEO_TEXTURE":"",t.decodeVideoTextureEmissive?"#define DECODE_VIDEO_TEXTURE_EMISSIVE":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 viewMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;",t.toneMapping!==qi?"#define TONE_MAPPING":"",t.toneMapping!==qi?Qe.tonemapping_pars_fragment:"",t.toneMapping!==qi?vS("toneMapping",t.toneMapping):"",t.dithering?"#define DITHERING":"",t.opaque?"#define OPAQUE":"",Qe.colorspace_pars_fragment,bS("linearToOutputTexel",t.outputColorSpace),xS(),t.useDepthPacking?"#define DEPTH_PACKING "+t.depthPacking:"",`
`].filter(rr).join(`
`)),r=Fh(r),r=Pf(r,t),r=Df(r,t),o=Fh(o),o=Pf(o,t),o=Df(o,t),r=Lf(r),o=Lf(o),t.isRawShaderMaterial!==!0&&(p=`#version 300 es
`,b=[u,"#define attribute in","#define varying out","#define texture2D texture"].join(`
`)+`
`+b,m=["#define varying in",t.glslVersion===Mu?"":"layout(location = 0) out highp vec4 pc_fragColor;",t.glslVersion===Mu?"":"#define gl_FragColor pc_fragColor","#define gl_FragDepthEXT gl_FragDepth","#define texture2D texture","#define textureCube texture","#define texture2DProj textureProj","#define texture2DLodEXT textureLod","#define texture2DProjLodEXT textureProjLod","#define textureCubeLodEXT textureLod","#define texture2DGradEXT textureGrad","#define texture2DProjGradEXT textureProjGrad","#define textureCubeGradEXT textureGrad"].join(`
`)+`
`+m);const x=p+b+r,y=p+m+o,v=Af(s,s.VERTEX_SHADER,x),S=Af(s,s.FRAGMENT_SHADER,y);s.attachShader(g,v),s.attachShader(g,S),t.index0AttributeName!==void 0?s.bindAttribLocation(g,0,t.index0AttributeName):t.hasPositionAttribute===!0&&s.bindAttribLocation(g,0,"position"),s.linkProgram(g);function T(A){if(i.debug.checkShaderErrors){const R=s.getProgramInfoLog(g)||"",L=s.getShaderInfoLog(v)||"",F=s.getShaderInfoLog(S)||"",C=R.trim(),k=L.trim(),z=F.trim();let H=!0,J=!0;if(s.getProgramParameter(g,s.LINK_STATUS)===!1)if(H=!1,typeof i.debug.onShaderError=="function")i.debug.onShaderError(s,g,v,S);else{const G=Cf(s,v,"vertex"),j=Cf(s,S,"fragment");We("WebGLProgram: Shader Error "+s.getError()+" - VALIDATE_STATUS "+s.getProgramParameter(g,s.VALIDATE_STATUS)+`

Material Name: `+A.name+`
Material Type: `+A.type+`

Program Info Log: `+C+`
`+G+`
`+j)}else C!==""?Ne("WebGLProgram: Program Info Log:",C):(k===""||z==="")&&(J=!1);J&&(A.diagnostics={runnable:H,programLog:C,vertexShader:{log:k,prefix:b},fragmentShader:{log:z,prefix:m}})}s.deleteShader(v),s.deleteShader(S),_=new qo(s,g),M=MS(s,g)}let _;this.getUniforms=function(){return _===void 0&&T(this),_};let M;this.getAttributes=function(){return M===void 0&&T(this),M};let D=t.rendererExtensionParallelShaderCompile===!1;return this.isReady=function(){return D===!1&&(D=s.getProgramParameter(g,fS)),D},this.destroy=function(){n.releaseStatesOfProgram(this),s.deleteProgram(g),this.program=void 0},this.type=t.shaderType,this.name=t.shaderName,this.id=pS++,this.cacheKey=e,this.usedTimes=1,this.program=g,this.vertexShader=v,this.fragmentShader=S,this}let FS=0;class US{constructor(){this.shaderCache=new Map,this.materialCache=new Map}update(e,t,n){const s=this._getShaderCacheForMaterial(e);return s.has(t)===!1&&(s.add(t),t.usedTimes++),s.has(n)===!1&&(s.add(n),n.usedTimes++),this}remove(e){const t=this.materialCache.get(e);for(const n of t)n.usedTimes--,n.usedTimes===0&&this.shaderCache.delete(n.code);return this.materialCache.delete(e),this}getVertexShaderStage(e){return this._getShaderStage(e.vertexShader)}getFragmentShaderStage(e){return this._getShaderStage(e.fragmentShader)}dispose(){this.shaderCache.clear(),this.materialCache.clear()}_getShaderCacheForMaterial(e){const t=this.materialCache;let n=t.get(e);return n===void 0&&(n=new Set,t.set(e,n)),n}_getShaderStage(e){const t=this.shaderCache;let n=t.get(e);return n===void 0&&(n=new OS(e),t.set(e,n)),n}}class OS{constructor(e){this.id=FS++,this.code=e,this.usedTimes=0}}function kS(i){return i===Us||i===tl||i===nl}function BS(i,e,t,n,s,a){const r=new bd,o=new US,l=new Set,c=[],h=new Map,d=n.logarithmicDepthBuffer,u={MeshDepthMaterial:"depth",MeshDistanceMaterial:"distance",MeshNormalMaterial:"normal",MeshBasicMaterial:"basic",MeshLambertMaterial:"lambert",MeshPhongMaterial:"phong",MeshToonMaterial:"toon",MeshStandardMaterial:"physical",MeshPhysicalMaterial:"physical",MeshMatcapMaterial:"matcap",LineBasicMaterial:"basic",LineDashedMaterial:"dashed",PointsMaterial:"points",ShadowMaterial:"shadow",SpriteMaterial:"sprite"};function f(_){return l.add(_),_===0?"uv":`uv${_}`}function g(_,M,D,A,R,L){const F=A.fog,C=R.geometry,k=_.isMeshStandardMaterial||_.isMeshLambertMaterial||_.isMeshPhongMaterial?A.environment:null,z=_.isMeshStandardMaterial||_.isMeshLambertMaterial&&!_.envMap||_.isMeshPhongMaterial&&!_.envMap,H=e.get(_.envMap||k,z),J=u[_.type];let G=n.precision;_.precision!==null&&(G=n.getMaxPrecision(_.precision),G!==_.precision&&Ne("WebGLProgram.getParameters:",_.precision,"not supported, using",G,"instead."));const j=C.morphAttributes.position||C.morphAttributes.normal||C.morphAttributes.color,ee=j!==void 0?j.length:0;let he=0;C.morphAttributes.position!==void 0&&(he=1),C.morphAttributes.normal!==void 0&&(he=2),C.morphAttributes.color!==void 0&&(he=3);let re,V,se,me;if(J){const Se=mi[J];re=Se.vertexShader,V=Se.fragmentShader}else{re=_.vertexShader,V=_.fragmentShader;const Se=o.getVertexShaderStage(_),bt=o.getFragmentShaderStage(_);o.update(_,Se,bt),se=Se.id,me=bt.id}const we=i.getRenderTarget(),le=i.state.buffers.depth.getReversed(),_e=R.isInstancedMesh===!0,ne=R.isBatchedMesh===!0,ie=!!_.map,ae=!!_.matcap,Fe=!!H,De=Fe&&H.isPMREMTexture===!0,He=!!_.aoMap,Ve=!!_.lightMap,lt=!!_.bumpMap&&_.wireframe===!1,je=!!_.normalMap,an=!!_.displacementMap,Et=!!_.emissiveMap,Gt=!!_.metalnessMap,Ht=!!_.roughnessMap,Vt=_.anisotropy>0,B=_.clearcoat>0,Mt=_.diffuseRoughness>0,ht=_.dispersion>0,ft=_.retroreflectivity>0,ge=_.iridescence>0,At=_.sheen>0,Ue=_.transmission>0,Ge=Vt&&!!_.anisotropyMap,P=B&&!!_.clearcoatMap,w=B&&!!_.clearcoatNormalMap,W=B&&!!_.clearcoatRoughnessMap,oe=Mt&&!!_.diffuseRoughnessMap,te=ge&&!!_.iridescenceMap,de=ge&&!!_.iridescenceThicknessMap,pe=At&&!!_.sheenColorMap,$=At&&!!_.sheenRoughnessMap,Z=!!_.specularMap,ue=!!_.specularColorMap,I=!!_.specularIntensityMap,Q=Ue&&!!_.transmissionMap,Y=Ue&&!!_.thicknessMap,ve=!!_.gradientMap,fe=!!_.alphaMap,be=_.alphaTest>0,Oe=!!_.alphaHash,Ze=!!_.extensions;let ce=qi;_.toneMapped&&(we===null||we.isXRRenderTarget===!0)&&(ce=i.toneMapping);const ze=De?H.isCompressedCubeTexture?H.image[0].mipmaps:H.mipmaps:null,Je={shaderID:J,shaderType:_.type,shaderName:_.name,vertexShader:re,fragmentShader:V,defines:_.defines,customVertexShaderID:se,customFragmentShaderID:me,isRawShaderMaterial:_.isRawShaderMaterial===!0,glslVersion:_.glslVersion,precision:G,batching:ne,batchingColor:ne&&R._colorsTexture!==null,instancing:_e,instancingColor:_e&&R.instanceColor!==null,instancingMorph:_e&&R.morphTexture!==null,outputColorSpace:we===null?i.outputColorSpace:we.isXRRenderTarget===!0?we.texture.colorSpace:st.workingColorSpace,alphaToCoverage:!!_.alphaToCoverage,map:ie,matcap:ae,envMap:Fe,envMapMode:Fe&&H.mapping,envMapPMREM:De,envMapMaxLod:De?ze.length-1:null,envMapSize:De?ze[0].width:null,aoMap:He,lightMap:Ve,bumpMap:lt,normalMap:je,displacementMap:an,emissiveMap:Et,normalMapObjectSpace:je&&_.normalMapType===R1,normalMapTangentSpace:je&&_.normalMapType===il,packedNormalMap:je&&_.normalMapType===il&&kS(_.normalMap.format),metalnessMap:Gt,roughnessMap:Ht,anisotropy:Vt,anisotropyMap:Ge,clearcoat:B,clearcoatMap:P,clearcoatNormalMap:w,clearcoatRoughnessMap:W,diffuseRoughness:Mt,diffuseRoughnessMap:oe,dispersion:ht,retroreflection:ft,iridescence:ge,iridescenceMap:te,iridescenceThicknessMap:de,sheen:At,sheenColorMap:pe,sheenRoughnessMap:$,specularMap:Z,specularColorMap:ue,specularIntensityMap:I,transmission:Ue,transmissionMap:Q,thicknessMap:Y,gradientMap:ve,opaque:_.transparent===!1&&_.blending===fr&&_.alphaToCoverage===!1,alphaMap:fe,alphaTest:be,alphaHash:Oe,combine:_.combine,mapUv:ie&&f(_.map.channel),aoMapUv:He&&f(_.aoMap.channel),lightMapUv:Ve&&f(_.lightMap.channel),bumpMapUv:lt&&f(_.bumpMap.channel),normalMapUv:je&&f(_.normalMap.channel),displacementMapUv:an&&f(_.displacementMap.channel),emissiveMapUv:Et&&f(_.emissiveMap.channel),metalnessMapUv:Gt&&f(_.metalnessMap.channel),roughnessMapUv:Ht&&f(_.roughnessMap.channel),anisotropyMapUv:Ge&&f(_.anisotropyMap.channel),clearcoatMapUv:P&&f(_.clearcoatMap.channel),clearcoatNormalMapUv:w&&f(_.clearcoatNormalMap.channel),clearcoatRoughnessMapUv:W&&f(_.clearcoatRoughnessMap.channel),diffuseRoughnessMapUv:oe&&f(_.diffuseRoughnessMap.channel),iridescenceMapUv:te&&f(_.iridescenceMap.channel),iridescenceThicknessMapUv:de&&f(_.iridescenceThicknessMap.channel),sheenColorMapUv:pe&&f(_.sheenColorMap.channel),sheenRoughnessMapUv:$&&f(_.sheenRoughnessMap.channel),specularMapUv:Z&&f(_.specularMap.channel),specularColorMapUv:ue&&f(_.specularColorMap.channel),specularIntensityMapUv:I&&f(_.specularIntensityMap.channel),transmissionMapUv:Q&&f(_.transmissionMap.channel),thicknessMapUv:Y&&f(_.thicknessMap.channel),alphaMapUv:fe&&f(_.alphaMap.channel),vertexTangents:!!C.attributes.tangent&&(je||Vt),vertexNormals:!!C.attributes.normal,vertexColors:_.vertexColors,vertexAlphas:_.vertexColors===!0&&!!C.attributes.color&&C.attributes.color.itemSize===4,pointsUvs:R.isPoints===!0&&!!C.attributes.uv&&(ie||fe),fog:!!F,useFog:_.fog===!0,fogExp2:!!F&&F.isFogExp2,flatShading:_.wireframe===!1&&(_.flatShading===!0||C.attributes.normal===void 0&&je===!1&&(_.isMeshLambertMaterial||_.isMeshPhongMaterial||_.isMeshStandardMaterial||_.isMeshPhysicalMaterial)),sizeAttenuation:_.sizeAttenuation===!0,logarithmicDepthBuffer:d,reversedDepthBuffer:le,skinning:R.isSkinnedMesh===!0,hasPositionAttribute:C.attributes.position!==void 0,morphTargets:C.morphAttributes.position!==void 0,morphNormals:C.morphAttributes.normal!==void 0,morphColors:C.morphAttributes.color!==void 0,morphTargetsCount:ee,morphTextureStride:he,numSunLights:M.sun.length,numDirLights:M.directional.length,numPointLights:M.point.length,numSpotLights:M.spot.length,numSpotLightMaps:M.spotLightMap.length,numRectAreaLights:M.rectArea.length,numHemiLights:M.hemi.length,numSunLightShadows:M.sunShadowMap.length,numDirLightShadows:M.directionalShadowMap.length,numPointLightShadows:M.pointShadowMap.length,numSpotLightShadows:M.spotShadowMap.length,numSpotLightShadowsWithMaps:M.numSpotLightShadowsWithMaps,numLightProbes:M.numLightProbes,numLightProbeGrids:L.filter(Se=>Se.texture!==null).length,numClippingPlanes:a.numPlanes,numClipIntersection:a.numIntersection,dithering:_.dithering,shadowMapEnabled:i.shadowMap.enabled&&D.length>0,shadowMapType:i.shadowMap.type,toneMapping:ce,decodeVideoTexture:ie&&_.map.isVideoTexture===!0&&st.getTransfer(_.map.colorSpace)===_t,decodeVideoTextureEmissive:Et&&_.emissiveMap.isVideoTexture===!0&&st.getTransfer(_.emissiveMap.colorSpace)===_t,premultipliedAlpha:_.premultipliedAlpha,doubleSided:_.side===Nn,flipSided:_.side===fn,useDepthPacking:_.depthPacking>=0,depthPacking:_.depthPacking||0,index0AttributeName:_.index0AttributeName,extensionClipCullDistance:Ze&&_.extensions.clipCullDistance===!0&&t.has("WEBGL_clip_cull_distance"),extensionMultiDraw:(Ze&&_.extensions.multiDraw===!0||ne)&&t.has("WEBGL_multi_draw"),rendererExtensionParallelShaderCompile:t.has("KHR_parallel_shader_compile"),customProgramCacheKey:_.customProgramCacheKey()};return Je.vertexUv1s=l.has(1),Je.vertexUv2s=l.has(2),Je.vertexUv3s=l.has(3),l.clear(),Je}function b(_){const M=[];if(_.shaderID?M.push(_.shaderID):(M.push(_.customVertexShaderID),M.push(_.customFragmentShaderID)),_.defines!==void 0)for(const D in _.defines)M.push(D),M.push(_.defines[D]);return _.isRawShaderMaterial===!1&&(m(M,_),p(M,_),M.push(i.outputColorSpace)),M.push(_.customProgramCacheKey),M.join()}function m(_,M){_.push(M.precision),_.push(M.outputColorSpace),_.push(M.envMapMode),_.push(M.envMapPMREM),_.push(M.envMapMaxLod),_.push(M.envMapSize),_.push(M.mapUv),_.push(M.alphaMapUv),_.push(M.lightMapUv),_.push(M.aoMapUv),_.push(M.bumpMapUv),_.push(M.normalMapUv),_.push(M.displacementMapUv),_.push(M.emissiveMapUv),_.push(M.metalnessMapUv),_.push(M.roughnessMapUv),_.push(M.anisotropyMapUv),_.push(M.clearcoatMapUv),_.push(M.clearcoatNormalMapUv),_.push(M.clearcoatRoughnessMapUv),_.push(M.diffuseRoughnessMapUv),_.push(M.iridescenceMapUv),_.push(M.iridescenceThicknessMapUv),_.push(M.sheenColorMapUv),_.push(M.sheenRoughnessMapUv),_.push(M.specularMapUv),_.push(M.specularColorMapUv),_.push(M.specularIntensityMapUv),_.push(M.transmissionMapUv),_.push(M.thicknessMapUv),_.push(M.combine),_.push(M.fogExp2),_.push(M.sizeAttenuation),_.push(M.morphTargetsCount),_.push(M.numSunLights),_.push(M.numDirLights),_.push(M.numPointLights),_.push(M.numSpotLights),_.push(M.numSpotLightMaps),_.push(M.numHemiLights),_.push(M.numRectAreaLights),_.push(M.numSunLightShadows),_.push(M.numDirLightShadows),_.push(M.numPointLightShadows),_.push(M.numSpotLightShadows),_.push(M.numSpotLightShadowsWithMaps),_.push(M.numLightProbes),_.push(M.numLightProbeGrids),_.push(M.shadowMapType),_.push(M.toneMapping),_.push(M.numClippingPlanes),_.push(M.numClipIntersection),_.push(M.depthPacking)}function p(_,M){r.disableAll(),M.instancing&&r.enable(0),M.instancingColor&&r.enable(1),M.instancingMorph&&r.enable(2),M.matcap&&r.enable(3),M.envMap&&r.enable(4),M.normalMapObjectSpace&&r.enable(5),M.normalMapTangentSpace&&r.enable(6),M.clearcoat&&r.enable(7),M.iridescence&&r.enable(8),M.alphaTest&&r.enable(9),M.vertexColors&&r.enable(10),M.vertexAlphas&&r.enable(11),M.vertexUv1s&&r.enable(12),M.vertexUv2s&&r.enable(13),M.vertexUv3s&&r.enable(14),M.vertexTangents&&r.enable(15),M.anisotropy&&r.enable(16),M.alphaHash&&r.enable(17),M.batching&&r.enable(18),M.dispersion&&r.enable(19),M.retroreflection&&r.enable(24),M.diffuseRoughness&&r.enable(25),M.batchingColor&&r.enable(20),M.gradientMap&&r.enable(21),M.packedNormalMap&&r.enable(22),M.vertexNormals&&r.enable(23),_.push(r.mask),r.disableAll(),M.fog&&r.enable(0),M.useFog&&r.enable(1),M.flatShading&&r.enable(2),M.logarithmicDepthBuffer&&r.enable(3),M.reversedDepthBuffer&&r.enable(4),M.skinning&&r.enable(5),M.morphTargets&&r.enable(6),M.morphNormals&&r.enable(7),M.morphColors&&r.enable(8),M.premultipliedAlpha&&r.enable(9),M.shadowMapEnabled&&r.enable(10),M.doubleSided&&r.enable(11),M.flipSided&&r.enable(12),M.useDepthPacking&&r.enable(13),M.dithering&&r.enable(14),M.transmission&&r.enable(15),M.sheen&&r.enable(16),M.opaque&&r.enable(17),M.pointsUvs&&r.enable(18),M.decodeVideoTexture&&r.enable(19),M.decodeVideoTextureEmissive&&r.enable(20),M.alphaToCoverage&&r.enable(21),M.numLightProbeGrids>0&&r.enable(22),M.hasPositionAttribute&&r.enable(23),_.push(r.mask)}function x(_){const M=u[_.type];let D;if(M){const A=mi[M];D=Gi.clone(A.uniforms)}else D=_.uniforms;return D}function y(_,M){let D=h.get(M);return D!==void 0?++D.usedTimes:(D=new NS(i,M,_,s),c.push(D),h.set(M,D)),D}function v(_){if(--_.usedTimes===0){const M=c.indexOf(_);c[M]=c[c.length-1],c.pop(),h.delete(_.cacheKey),_.destroy()}}function S(_){o.remove(_)}function T(){o.dispose()}return{getParameters:g,getProgramCacheKey:b,getUniforms:x,acquireProgram:y,releaseProgram:v,releaseShaderCache:S,programs:c,dispose:T}}function zS(){let i=new WeakMap;function e(r){return i.has(r)}function t(r){let o=i.get(r);return o===void 0&&(o={},i.set(r,o)),o}function n(r){i.delete(r)}function s(r,o,l){i.get(r)[o]=l}function a(){i=new WeakMap}return{has:e,get:t,remove:n,update:s,dispose:a}}function GS(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.material.id!==e.material.id?i.material.id-e.material.id:i.materialVariant!==e.materialVariant?i.materialVariant-e.materialVariant:i.z!==e.z?i.z-e.z:i.id-e.id}function Nf(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.z!==e.z?e.z-i.z:i.id-e.id}function Ff(){const i=[];let e=0;const t=[],n=[],s=[];function a(){e=0,t.length=0,n.length=0,s.length=0}function r(u){let f=0;return u.isInstancedMesh&&(f+=2),u.isSkinnedMesh&&(f+=1),f}function o(u,f,g,b,m,p){let x=i[e];return x===void 0?(x={id:u.id,object:u,geometry:f,material:g,materialVariant:r(u),groupOrder:b,renderOrder:u.renderOrder,z:m,group:p},i[e]=x):(x.id=u.id,x.object=u,x.geometry=f,x.material=g,x.materialVariant=r(u),x.groupOrder=b,x.renderOrder=u.renderOrder,x.z=m,x.group=p),e++,x}function l(u,f,g,b,m,p,x){x.reversedDepth===!0&&(m=-m);const y=o(u,f,g,b,m,p);g.transmission>0?n.push(y):g.transparent===!0?s.push(y):t.push(y)}function c(u,f,g,b,m,p){const x=o(u,f,g,b,m,p);g.transmission>0?n.unshift(x):g.transparent===!0?s.unshift(x):t.unshift(x)}function h(u,f){t.length>1&&t.sort(u||GS),n.length>1&&n.sort(f||Nf),s.length>1&&s.sort(f||Nf)}function d(){for(let u=e,f=i.length;u<f;u++){const g=i[u];if(g.id===null)break;g.id=null,g.object=null,g.geometry=null,g.material=null,g.group=null}}return{opaque:t,transmissive:n,transparent:s,init:a,push:l,unshift:c,finish:d,sort:h}}function HS(){let i=new WeakMap;function e(n,s){const a=i.get(n);let r;return a===void 0?(r=new Ff,i.set(n,[r])):s>=a.length?(r=new Ff,a.push(r)):r=a[s],r}function t(){i=new WeakMap}return{get:e,dispose:t}}function VS(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={direction:new N,color:new Ie};break;case"SpotLight":t={position:new N,direction:new N,color:new Ie,distance:0,coneCos:0,penumbraCos:0,decay:0};break;case"PointLight":t={position:new N,color:new Ie,distance:0,decay:0};break;case"HemisphereLight":t={direction:new N,skyColor:new Ie,groundColor:new Ie};break;case"RectAreaLight":t={color:new Ie,position:new N,halfWidth:new N,halfHeight:new N};break}return i[e.id]=t,t}}}function WS(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new Ee};break;case"SpotLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new Ee};break;case"PointLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new Ee,shadowCameraNear:1,shadowCameraFar:1e3};break}return i[e.id]=t,t}}}let qS=0;function XS(i,e){return(e.castShadow?2:0)-(i.castShadow?2:0)+(e.map?1:0)-(i.map?1:0)}function jS(i){const e=new VS,t=WS(),n={version:0,hash:{sunLength:-1,directionalLength:-1,pointLength:-1,spotLength:-1,rectAreaLength:-1,hemiLength:-1,numSunShadows:-1,numDirectionalShadows:-1,numPointShadows:-1,numSpotShadows:-1,numSpotMaps:-1,numLightProbes:-1},ambient:[0,0,0],probe:[],sun:[],sunShadow:[],sunShadowMap:[],sunShadowMatrix:[],sunShadowCascade:[],directional:[],directionalShadow:[],directionalShadowMap:[],directionalShadowMatrix:[],spot:[],spotLightMap:[],spotShadow:[],spotShadowMap:[],spotLightMatrix:[],rectArea:[],rectAreaLTC1:null,rectAreaLTC2:null,point:[],pointShadow:[],pointShadowMap:[],pointShadowMatrix:[],hemi:[],numSpotLightShadowsWithMaps:0,numLightProbes:0};for(let c=0;c<9;c++)n.probe.push(new N);const s=new N,a=new Xe,r=new Xe;function o(c){let h=0,d=0,u=0;for(let L=0;L<9;L++)n.probe[L].set(0,0,0);let f=0,g=0,b=0,m=0,p=0,x=0,y=0,v=0,S=0,T=0,_=0,M=0,D=0,A=0;c.sort(XS);for(let L=0,F=c.length;L<F;L++){const C=c[L],k=C.color,z=C.intensity,H=C.distance;let J=null;if(C.shadow&&C.shadow.map&&(C.shadow.map.texture.format===Us?J=C.shadow.map.texture:J=C.shadow.map.depthTexture||C.shadow.map.texture),C.isAmbientLight)h+=k.r*z,d+=k.g*z,u+=k.b*z;else if(C.isLightProbe){for(let G=0;G<9;G++)n.probe[G].addScaledVector(C.sh.coefficients[G],z);A++}else if(C.isSunLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),C.castShadow){const j=C.shadow,ee=t.get(C);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize.copy(j.mapSize).multiply(j.getFrameExtents()),n.sunShadow[g]=ee,n.sunShadowMap[g]=J;const he=j.getViewportCount();for(let re=0;re<he;re++)n.sunShadowMatrix[b+re]=j.getMatrix(re),n.sunShadowCascade[b+re]=j._cascadeData[re];b+=he,g++}n.sun[f]=G,f++}else if(C.isDirectionalLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),C.castShadow){const j=C.shadow,ee=t.get(C);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,n.directionalShadow[m]=ee,n.directionalShadowMap[m]=J,n.directionalShadowMatrix[m]=C.shadow.matrix,S++}n.directional[m]=G,m++}else if(C.isSpotLight){const G=e.get(C);G.position.setFromMatrixPosition(C.matrixWorld),G.color.copy(k).multiplyScalar(z),G.distance=H,G.coneCos=Math.cos(C.angle),G.penumbraCos=Math.cos(C.angle*(1-C.penumbra)),G.decay=C.decay,n.spot[x]=G;const j=C.shadow;if(C.map&&(n.spotLightMap[M]=C.map,M++,j.updateMatrices(C),C.castShadow&&D++),n.spotLightMatrix[x]=j.matrix,C.castShadow){const ee=t.get(C);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,n.spotShadow[x]=ee,n.spotShadowMap[x]=J,_++}x++}else if(C.isRectAreaLight){const G=e.get(C);G.color.copy(k).multiplyScalar(z),G.halfWidth.set(C.width*.5,0,0),G.halfHeight.set(0,C.height*.5,0),n.rectArea[y]=G,y++}else if(C.isPointLight){const G=e.get(C);if(G.color.copy(C.color).multiplyScalar(C.intensity),G.distance=C.distance,G.decay=C.decay,C.castShadow){const j=C.shadow,ee=t.get(C);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,ee.shadowCameraNear=j.camera.near,ee.shadowCameraFar=j.camera.far,n.pointShadow[p]=ee,n.pointShadowMap[p]=J,n.pointShadowMatrix[p]=C.shadow.matrix,T++}n.point[p]=G,p++}else if(C.isHemisphereLight){const G=e.get(C);G.skyColor.copy(C.color).multiplyScalar(z),G.groundColor.copy(C.groundColor).multiplyScalar(z),n.hemi[v]=G,v++}}y>0&&(i.has("OES_texture_float_linear")===!0?(n.rectAreaLTC1=Me.LTC_FLOAT_1,n.rectAreaLTC2=Me.LTC_FLOAT_2):(n.rectAreaLTC1=Me.LTC_HALF_1,n.rectAreaLTC2=Me.LTC_HALF_2)),n.ambient[0]=h,n.ambient[1]=d,n.ambient[2]=u;const R=n.hash;(R.sunLength!==f||R.directionalLength!==m||R.pointLength!==p||R.spotLength!==x||R.rectAreaLength!==y||R.hemiLength!==v||R.numSunShadows!==g||R.numDirectionalShadows!==S||R.numPointShadows!==T||R.numSpotShadows!==_||R.numSpotMaps!==M||R.numLightProbes!==A)&&(n.sun.length=f,n.directional.length=m,n.spot.length=x,n.rectArea.length=y,n.point.length=p,n.hemi.length=v,n.sunShadow.length=g,n.sunShadowMap.length=g,n.sunShadowMatrix.length=b,n.sunShadowCascade.length=b,n.directionalShadow.length=S,n.directionalShadowMap.length=S,n.directionalShadowMatrix.length=S,n.pointShadow.length=T,n.pointShadowMap.length=T,n.pointShadowMatrix.length=T,n.spotShadow.length=_,n.spotShadowMap.length=_,n.spotLightMatrix.length=_+M-D,n.spotLightMap.length=M,n.numSpotLightShadowsWithMaps=D,n.numLightProbes=A,R.sunLength=f,R.directionalLength=m,R.pointLength=p,R.spotLength=x,R.rectAreaLength=y,R.hemiLength=v,R.numSunShadows=g,R.numDirectionalShadows=S,R.numPointShadows=T,R.numSpotShadows=_,R.numSpotMaps=M,R.numLightProbes=A,n.version=qS++)}function l(c,h){let d=0,u=0,f=0,g=0,b=0,m=0;const p=h.matrixWorldInverse;for(let x=0,y=c.length;x<y;x++){const v=c[x];if(v.isSunLight){const S=n.sun[d];S.direction.setFromMatrixPosition(v.matrixWorld),S.direction.transformDirection(p),d++}else if(v.isDirectionalLight){const S=n.directional[u];S.direction.setFromMatrixPosition(v.matrixWorld),s.setFromMatrixPosition(v.target.matrixWorld),S.direction.sub(s),S.direction.transformDirection(p),u++}else if(v.isSpotLight){const S=n.spot[g];S.position.setFromMatrixPosition(v.matrixWorld),S.position.applyMatrix4(p),S.direction.setFromMatrixPosition(v.matrixWorld),s.setFromMatrixPosition(v.target.matrixWorld),S.direction.sub(s),S.direction.transformDirection(p),g++}else if(v.isRectAreaLight){const S=n.rectArea[b];S.position.setFromMatrixPosition(v.matrixWorld),S.position.applyMatrix4(p),r.identity(),a.copy(v.matrixWorld),a.premultiply(p),r.extractRotation(a),S.halfWidth.set(v.width*.5,0,0),S.halfHeight.set(0,v.height*.5,0),S.halfWidth.applyMatrix4(r),S.halfHeight.applyMatrix4(r),b++}else if(v.isPointLight){const S=n.point[f];S.position.setFromMatrixPosition(v.matrixWorld),S.position.applyMatrix4(p),f++}else if(v.isHemisphereLight){const S=n.hemi[m];S.direction.setFromMatrixPosition(v.matrixWorld),S.direction.transformDirection(p),m++}}}return{setup:o,setupView:l,state:n}}function Uf(i){const e=new jS(i),t=[],n=[],s=[];function a(d){h.camera=d,t.length=0,n.length=0,s.length=0}function r(d){d.isLightProbeGrid?s.push(d):t.push(d)}function o(d){n.push(d)}function l(){e.setup(t),s.sort((d,u)=>d.priority-u.priority||d.id-u.id)}function c(d){e.setupView(t,d)}const h={lightsArray:t,shadowsArray:n,lightProbeGridArray:s,camera:null,lights:e,transmissionRenderTarget:{},textureUnits:0};return{init:a,state:h,setupLights:l,setupLightsView:c,pushLight:r,pushShadow:o}}function KS(i){let e=new WeakMap;function t(s,a=0){const r=e.get(s);let o;return r===void 0?(o=new Uf(i),e.set(s,[o])):a>=r.length?(o=new Uf(i),r.push(o)):o=r[a],o}function n(){e=new WeakMap}return{get:t,dispose:n}}const $S=`void main() {
	gl_Position = vec4( position, 1.0 );
}`,YS=`uniform sampler2D shadow_pass;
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
}`,JS=[new N(1,0,0),new N(-1,0,0),new N(0,1,0),new N(0,-1,0),new N(0,0,1),new N(0,0,-1)],ZS=[new N(0,-1,0),new N(0,-1,0),new N(0,0,1),new N(0,0,-1),new N(0,-1,0),new N(0,-1,0)],Of=new Xe,$a=new N,gc=new N;function QS(i,e,t){let n=new Lr;const s=new Ee,a=new Ee,r=new Tt,o=new kb,l=new Bb,c={},h=t.maxTextureSize,d={[ls]:fn,[fn]:ls,[Nn]:Nn},u=new It({defines:{VSM_SAMPLES:8},uniforms:{shadow_pass:{value:null},resolution:{value:new Ee},radius:{value:4}},vertexShader:$S,fragmentShader:YS}),f=u.clone();f.defines.HORIZONTAL_PASS=1;const g=new Yt;g.setAttribute("position",new Tn(new Float32Array([-1,-1,.5,3,-1,.5,-1,3,.5]),3));const b=new it(g,u),m=this;this.enabled=!1,this.autoUpdate=!0,this.needsUpdate=!1,this.type=ur;let p=this.type;this.render=function(T,_,M){if(m.enabled===!1||m.autoUpdate===!1&&m.needsUpdate===!1||T.length===0)return;this.type===o1&&(Ne("WebGLShadowMap: PCFSoftShadowMap has been removed. Using PCFShadowMap instead."),this.type=ur);const D=i.getRenderTarget(),A=i.getActiveCubeFace(),R=i.getActiveMipmapLevel(),L=i.state;L.setBlending(yn),L.buffers.depth.getReversed()===!0?L.buffers.color.setClear(0,0,0,0):L.buffers.color.setClear(1,1,1,1),L.buffers.depth.setTest(!0),L.setScissorTest(!1);const F=p!==this.type;F&&_.traverse(function(C){C.material&&(Array.isArray(C.material)?C.material.forEach(k=>k.needsUpdate=!0):C.material.needsUpdate=!0)});for(let C=0,k=T.length;C<k;C++){const z=T[C],H=z.shadow;if(H===void 0){Ne("WebGLShadowMap:",z,"has no shadow.");continue}if(H.autoUpdate===!1&&H.needsUpdate===!1)continue;s.copy(H.mapSize);const J=H.getFrameExtents();s.multiply(J),a.copy(H.mapSize),(s.x>h||s.y>h)&&(s.x>h&&(a.x=Math.floor(h/J.x),s.x=a.x*J.x,H.mapSize.x=a.x),s.y>h&&(a.y=Math.floor(h/J.y),s.y=a.y*J.y,H.mapSize.y=a.y));const G=i.state.buffers.depth.getReversed();if(H.camera._reversedDepth=G,H.map===null||F===!0){if(H.map!==null&&(H.map.depthTexture!==null&&(H.map.depthTexture.dispose(),H.map.depthTexture=null),H.map.dispose()),this.type===nr){if(z.isPointLight){Ne("WebGLShadowMap: VSM shadow maps are not supported for PointLights. Use PCF or BasicShadowMap instead.");continue}H.map=new _n(s.x,s.y,{format:Us,type:jt,minFilter:Nt,magFilter:Nt,generateMipmaps:!1}),H.map.texture.name=z.name+".shadowMap",H.map.depthTexture=new ks(s.x,s.y,wn),H.map.depthTexture.name=z.name+".shadowMapDepth",H.map.depthTexture.format=cs,H.map.depthTexture.compareFunction=null,H.map.depthTexture.minFilter=Ft,H.map.depthTexture.magFilter=Ft}else z.isPointLight?(H.map=new Dd(s.x),H.map.depthTexture=new Tm(s.x,Si)):(H.map=new _n(s.x,s.y),H.map.depthTexture=new ks(s.x,s.y,Si)),H.map.depthTexture.name=z.name+".shadowMap",H.map.depthTexture.format=cs,this.type===ur?(H.map.depthTexture.compareFunction=G?om:rm,H.map.depthTexture.minFilter=Nt,H.map.depthTexture.magFilter=Nt):(H.map.depthTexture.compareFunction=null,H.map.depthTexture.minFilter=Ft,H.map.depthTexture.magFilter=Ft);H.camera.updateProjectionMatrix()}H.map.isWebGLCubeRenderTarget!==!0&&(H.map.width!==s.x||H.map.height!==s.y)&&H.map.setSize(s.x,s.y);const j=H.map.isWebGLCubeRenderTarget?6:H.getViewportCount();z.isPointLight!==!0&&H.updateMatrices(z,M);const ee=(H.camera.layers.mask&4294967294)!==0?H.camera.layers:M.layers;for(let he=0;he<j;he++){const re=H.getCamera(he);if(z.isPointLight){const V=H.camera,se=H.matrix,me=z.distance||V.far;me!==V.far&&(V.far=me,V.updateProjectionMatrix()),$a.setFromMatrixPosition(z.matrixWorld),V.position.copy($a),gc.copy(V.position),gc.add(JS[he]),V.up.copy(ZS[he]),V.lookAt(gc),V.updateMatrixWorld(),se.makeTranslation(-$a.x,-$a.y,-$a.z),Of.multiplyMatrices(V.projectionMatrix,V.matrixWorldInverse),H._frustum.setFromProjectionMatrix(Of,V.coordinateSystem,V.reversedDepth)}if(H.map.isWebGLCubeRenderTarget)i.setRenderTarget(H.map,he),i.clear();else{he===0&&(i.setRenderTarget(H.map),i.clear());const V=H.getViewport(he);r.set(a.x*V.x,a.y*V.y,a.x*V.z,a.y*V.w),L.viewport(r)}n=H.getFrustum(he),v(_,M,re,z,ee,this.type)}H.isPointLightShadow!==!0&&this.type===nr&&x(H,M),H.needsUpdate=!1}p=this.type,m.needsUpdate=!1,i.setRenderTarget(D,A,R)};function x(T,_){const M=e.update(b);u.defines.VSM_SAMPLES!==T.blurSamples&&(u.defines.VSM_SAMPLES=T.blurSamples,f.defines.VSM_SAMPLES=T.blurSamples,u.needsUpdate=!0,f.needsUpdate=!0),T.mapPass===null?T.mapPass=new _n(s.x,s.y,{format:Us,type:jt}):(T.mapPass.width!==T.map.width||T.mapPass.height!==T.map.height)&&T.mapPass.setSize(T.map.width,T.map.height),u.uniforms.shadow_pass.value=T.map.depthTexture,u.uniforms.resolution.value.set(T.map.width,T.map.height),u.uniforms.radius.value=T.radius,i.setRenderTarget(T.mapPass),i.clear(),i.renderBufferDirect(_,null,M,u,b,null),f.uniforms.shadow_pass.value=T.mapPass.texture,f.uniforms.resolution.value.set(T.map.width,T.map.height),f.uniforms.radius.value=T.radius,i.setRenderTarget(T.map),i.clear(),i.renderBufferDirect(_,null,M,f,b,null)}function y(T,_,M,D){let A=null;const R=M.isPointLight===!0?T.customDistanceMaterial:T.customDepthMaterial;if(R!==void 0)A=R;else if(A=M.isPointLight===!0?l:o,i.localClippingEnabled&&_.clipShadows===!0&&Array.isArray(_.clippingPlanes)&&_.clippingPlanes.length!==0||_.displacementMap&&_.displacementScale!==0||_.alphaMap&&_.alphaTest>0||_.map&&_.alphaTest>0||_.alphaToCoverage===!0){const L=A.uuid,F=_.uuid;let C=c[L];C===void 0&&(C={},c[L]=C);let k=C[F];k===void 0&&(k=A.clone(),C[F]=k,_.addEventListener("dispose",S)),A=k}if(A.visible=_.visible,A.wireframe=_.wireframe,D===nr?A.side=_.shadowSide!==null?_.shadowSide:_.side:A.side=_.shadowSide!==null?_.shadowSide:d[_.side],A.alphaMap=_.alphaMap,A.alphaTest=_.alphaToCoverage===!0?.5:_.alphaTest,A.map=_.map,A.clipShadows=_.clipShadows,A.clippingPlanes=_.clippingPlanes,A.clipIntersection=_.clipIntersection,A.displacementMap=_.displacementMap,A.displacementScale=_.displacementScale,A.displacementBias=_.displacementBias,A.wireframeLinewidth=_.wireframeLinewidth,A.linewidth=_.linewidth,M.isPointLight===!0&&A.isMeshDistanceMaterial===!0){const L=i.properties.get(A);L.light=M}return A}function v(T,_,M,D,A,R){if(T.visible===!1)return;if(T.layers.test(A)&&(T.isMesh||T.isLine||T.isPoints)&&(T.castShadow||T.receiveShadow&&R===nr)&&(!T.frustumCulled||T.intersectsFrustum(n))){T.modelViewMatrix.multiplyMatrices(M.matrixWorldInverse,T.matrixWorld);const C=e.update(T),k=T.material;if(Array.isArray(k)){const z=C.groups;for(let H=0,J=z.length;H<J;H++){const G=z[H],j=k[G.materialIndex];if(j&&j.visible){const ee=y(T,j,D,R);T.onBeforeShadow(i,T,_,M,C,ee,G),i.renderBufferDirect(M,null,C,ee,T,G),T.onAfterShadow(i,T,_,M,C,ee,G)}}}else if(k.visible){const z=y(T,k,D,R);T.onBeforeShadow(i,T,_,M,C,z,null),i.renderBufferDirect(M,null,C,z,T,null),T.onAfterShadow(i,T,_,M,C,z,null)}}const F=T.children;for(let C=0,k=F.length;C<k;C++)v(F[C],_,M,D,A,R)}function S(T){T.target.removeEventListener("dispose",S);for(const M in c){const D=c[M],A=T.target.uuid;A in D&&(D[A].dispose(),delete D[A])}}}function e2(i,e){function t(){let I=!1;const Q=new Tt;let Y=null;const ve=new Tt(0,0,0,0);return{setMask:function(fe){Y!==fe&&!I&&(i.colorMask(fe,fe,fe,fe),Y=fe)},setLocked:function(fe){I=fe},setClear:function(fe,be,Oe,Ze,ce){ce===!0&&(fe*=Ze,be*=Ze,Oe*=Ze),Q.set(fe,be,Oe,Ze),ve.equals(Q)===!1&&(i.clearColor(fe,be,Oe,Ze),ve.copy(Q))},reset:function(){I=!1,Y=null,ve.set(-1,0,0,0)}}}function n(){let I=!1,Q=!1,Y=null,ve=null,fe=null;return{setReversed:function(be){if(Q!==be){const Oe=e.get("EXT_clip_control");be?Oe.clipControlEXT(Oe.LOWER_LEFT_EXT,Oe.ZERO_TO_ONE_EXT):Oe.clipControlEXT(Oe.LOWER_LEFT_EXT,Oe.NEGATIVE_ONE_TO_ONE_EXT),Q=be;const Ze=fe;fe=null,this.setClear(Ze)}},getReversed:function(){return Q},setTest:function(be){be?le(i.DEPTH_TEST):_e(i.DEPTH_TEST)},setMask:function(be){Y!==be&&!I&&(i.depthMask(be),Y=be)},setFunc:function(be){if(Q&&(be=B1[be]),ve!==be){switch(be){case jc:i.depthFunc(i.NEVER);break;case Kc:i.depthFunc(i.ALWAYS);break;case $c:i.depthFunc(i.LESS);break;case Sr:i.depthFunc(i.LEQUAL);break;case Yc:i.depthFunc(i.EQUAL);break;case Jc:i.depthFunc(i.GEQUAL);break;case Zc:i.depthFunc(i.GREATER);break;case Qc:i.depthFunc(i.NOTEQUAL);break;default:i.depthFunc(i.LEQUAL)}ve=be}},setLocked:function(be){I=be},setClear:function(be){fe!==be&&(fe=be,Q&&(be=1-be),i.clearDepth(be))},reset:function(){I=!1,Y=null,ve=null,fe=null,Q=!1}}}function s(){let I=!1,Q=null,Y=null,ve=null,fe=null,be=null,Oe=null,Ze=null,ce=null;return{setTest:function(ze){I||(ze?le(i.STENCIL_TEST):_e(i.STENCIL_TEST))},setMask:function(ze){Q!==ze&&!I&&(i.stencilMask(ze),Q=ze)},setFunc:function(ze,Je,Se){(Y!==ze||ve!==Je||fe!==Se)&&(i.stencilFunc(ze,Je,Se),Y=ze,ve=Je,fe=Se)},setOp:function(ze,Je,Se){(be!==ze||Oe!==Je||Ze!==Se)&&(i.stencilOp(ze,Je,Se),be=ze,Oe=Je,Ze=Se)},setLocked:function(ze){I=ze},setClear:function(ze){ce!==ze&&(i.clearStencil(ze),ce=ze)},reset:function(){I=!1,Q=null,Y=null,ve=null,fe=null,be=null,Oe=null,Ze=null,ce=null}}}const a=new t,r=new n,o=new s;let l={};const c=new WeakMap;let h={},d={},u={},f=new WeakMap,g=[],b=null,m=!1,p=null,x=null,y=null,v=null,S=null,T=null,_=null,M=new Ie(0,0,0),D=0,A=!1,R=null,L=null,F=null,C=null,k=null;const z=i.getParameter(i.MAX_COMBINED_TEXTURE_IMAGE_UNITS);let H=!1,J=0;const G=i.getParameter(i.VERSION);G.indexOf("WebGL")!==-1?(J=parseFloat(/^WebGL (\d)/.exec(G)[1]),H=J>=1):G.indexOf("OpenGL ES")!==-1&&(J=parseFloat(/^OpenGL ES (\d)/.exec(G)[1]),H=J>=2);let j=null,ee={};const he=i.getParameter(i.SCISSOR_BOX),re=i.getParameter(i.VIEWPORT),V=new Tt().fromArray(he),se=new Tt().fromArray(re);function me(I,Q,Y,ve){const fe=new Uint8Array(4),be=i.createTexture();i.bindTexture(I,be),i.texParameteri(I,i.TEXTURE_MIN_FILTER,i.NEAREST),i.texParameteri(I,i.TEXTURE_MAG_FILTER,i.NEAREST);for(let Oe=0;Oe<Y;Oe++)I===i.TEXTURE_3D||I===i.TEXTURE_2D_ARRAY?i.texImage3D(Q,0,i.RGBA,1,1,ve,0,i.RGBA,i.UNSIGNED_BYTE,fe):i.texImage2D(Q+Oe,0,i.RGBA,1,1,0,i.RGBA,i.UNSIGNED_BYTE,fe);return be}const we={};we[i.TEXTURE_2D]=me(i.TEXTURE_2D,i.TEXTURE_2D,1),we[i.TEXTURE_CUBE_MAP]=me(i.TEXTURE_CUBE_MAP,i.TEXTURE_CUBE_MAP_POSITIVE_X,6),we[i.TEXTURE_2D_ARRAY]=me(i.TEXTURE_2D_ARRAY,i.TEXTURE_2D_ARRAY,1,1),we[i.TEXTURE_3D]=me(i.TEXTURE_3D,i.TEXTURE_3D,1,1),a.setClear(0,0,0,1),r.setClear(1),o.setClear(0),le(i.DEPTH_TEST),r.setFunc(Sr),lt(!1),je(mu),le(i.CULL_FACE),He(yn);function le(I){h[I]!==!0&&(i.enable(I),h[I]=!0)}function _e(I){h[I]!==!1&&(i.disable(I),h[I]=!1)}function ne(I,Q){return u[I]!==Q?(i.bindFramebuffer(I,Q),u[I]=Q,I===i.DRAW_FRAMEBUFFER&&(u[i.FRAMEBUFFER]=Q),I===i.FRAMEBUFFER&&(u[i.DRAW_FRAMEBUFFER]=Q),!0):!1}function ie(I,Q){let Y=g,ve=!1;if(I){Y=f.get(Q),Y===void 0&&(Y=[],f.set(Q,Y));const fe=I.textures;if(Y.length!==fe.length||Y[0]!==i.COLOR_ATTACHMENT0){for(let be=0,Oe=fe.length;be<Oe;be++)Y[be]=i.COLOR_ATTACHMENT0+be;Y.length=fe.length,ve=!0}}else Y[0]!==i.BACK&&(Y[0]=i.BACK,ve=!0);ve&&i.drawBuffers(Y)}function ae(I){return b!==I?(i.useProgram(I),b=I,!0):!1}const Fe={[_i]:i.FUNC_ADD,[l1]:i.FUNC_SUBTRACT,[c1]:i.FUNC_REVERSE_SUBTRACT};Fe[h1]=i.MIN,Fe[d1]=i.MAX;const De={[ir]:i.ZERO,[u1]:i.ONE,[f1]:i.SRC_COLOR,[Vp]:i.SRC_ALPHA,[b1]:i.SRC_ALPHA_SATURATE,[Xc]:i.DST_COLOR,[qc]:i.DST_ALPHA,[p1]:i.ONE_MINUS_SRC_COLOR,[Wp]:i.ONE_MINUS_SRC_ALPHA,[g1]:i.ONE_MINUS_DST_COLOR,[m1]:i.ONE_MINUS_DST_ALPHA,[_1]:i.CONSTANT_COLOR,[v1]:i.ONE_MINUS_CONSTANT_COLOR,[x1]:i.CONSTANT_ALPHA,[y1]:i.ONE_MINUS_CONSTANT_ALPHA};function He(I,Q,Y,ve,fe,be,Oe,Ze,ce,ze){if(I===yn){m===!0&&(_e(i.BLEND),m=!1);return}if(m===!1&&(le(i.BLEND),m=!0),I!==Hp){if(I!==p||ze!==A){if((x!==_i||S!==_i)&&(i.blendEquation(i.FUNC_ADD),x=_i,S=_i),ze)switch(I){case fr:i.blendFuncSeparate(i.ONE,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case yr:i.blendFunc(i.ONE,i.ONE);break;case gu:i.blendFuncSeparate(i.ZERO,i.ONE_MINUS_SRC_COLOR,i.ZERO,i.ONE);break;case bu:i.blendFuncSeparate(i.DST_COLOR,i.ONE_MINUS_SRC_ALPHA,i.ZERO,i.ONE);break;default:We("WebGLState: Invalid blending: ",I);break}else switch(I){case fr:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case yr:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE,i.ONE,i.ONE);break;case gu:We("WebGLState: SubtractiveBlending requires material.premultipliedAlpha = true");break;case bu:We("WebGLState: MultiplyBlending requires material.premultipliedAlpha = true");break;default:We("WebGLState: Invalid blending: ",I);break}y=null,v=null,T=null,_=null,M.set(0,0,0),D=0,p=I,A=ze}return}fe=fe||Q,be=be||Y,Oe=Oe||ve,(Q!==x||fe!==S)&&(i.blendEquationSeparate(Fe[Q],Fe[fe]),x=Q,S=fe),(Y!==y||ve!==v||be!==T||Oe!==_)&&(i.blendFuncSeparate(De[Y],De[ve],De[be],De[Oe]),y=Y,v=ve,T=be,_=Oe),(Ze.equals(M)===!1||ce!==D)&&(i.blendColor(Ze.r,Ze.g,Ze.b,ce),M.copy(Ze),D=ce),p=I,A=!1}function Ve(I,Q){I.side===Nn?_e(i.CULL_FACE):le(i.CULL_FACE);let Y=I.side===fn;Q&&(Y=!Y),lt(Y),I.blending===fr&&I.transparent===!1?He(yn):He(I.blending,I.blendEquation,I.blendSrc,I.blendDst,I.blendEquationAlpha,I.blendSrcAlpha,I.blendDstAlpha,I.blendColor,I.blendAlpha,I.premultipliedAlpha),r.setFunc(I.depthFunc),r.setTest(I.depthTest),r.setMask(I.depthWrite),a.setMask(I.colorWrite);const ve=I.stencilWrite;o.setTest(ve),ve&&(o.setMask(I.stencilWriteMask),o.setFunc(I.stencilFunc,I.stencilRef,I.stencilFuncMask),o.setOp(I.stencilFail,I.stencilZFail,I.stencilZPass)),Et(I.polygonOffset,I.polygonOffsetFactor,I.polygonOffsetUnits),I.alphaToCoverage===!0?le(i.SAMPLE_ALPHA_TO_COVERAGE):_e(i.SAMPLE_ALPHA_TO_COVERAGE)}function lt(I){R!==I&&(I?i.frontFace(i.CW):i.frontFace(i.CCW),R=I)}function je(I){I!==a1?(le(i.CULL_FACE),I!==L&&(I===mu?i.cullFace(i.BACK):I===r1?i.cullFace(i.FRONT):i.cullFace(i.FRONT_AND_BACK))):_e(i.CULL_FACE),L=I}function an(I){I!==F&&(H&&i.lineWidth(I),F=I)}function Et(I,Q,Y){I?(le(i.POLYGON_OFFSET_FILL),(C!==Q||k!==Y)&&(C=Q,k=Y,r.getReversed()&&(Q=-Q,Y=-Y),i.polygonOffset(Q,Y))):_e(i.POLYGON_OFFSET_FILL)}function Gt(I){I?le(i.SCISSOR_TEST):_e(i.SCISSOR_TEST)}function Ht(I){I===void 0&&(I=i.TEXTURE0+z-1),j!==I&&(i.activeTexture(I),j=I)}function Vt(I,Q,Y){Y===void 0&&(j===null?Y=i.TEXTURE0+z-1:Y=j);let ve=ee[Y];ve===void 0&&(ve={type:void 0,texture:void 0},ee[Y]=ve),(ve.type!==I||ve.texture!==Q)&&(j!==Y&&(i.activeTexture(Y),j=Y),i.bindTexture(I,Q||we[I]),ve.type=I,ve.texture=Q)}function B(){const I=ee[j];I!==void 0&&I.type!==void 0&&(i.bindTexture(I.type,null),I.type=void 0,I.texture=void 0)}function Mt(){try{i.compressedTexImage2D(...arguments)}catch(I){We("WebGLState:",I)}}function ht(){try{i.compressedTexImage3D(...arguments)}catch(I){We("WebGLState:",I)}}function ft(){try{i.texSubImage2D(...arguments)}catch(I){We("WebGLState:",I)}}function ge(){try{i.texSubImage3D(...arguments)}catch(I){We("WebGLState:",I)}}function At(){try{i.compressedTexSubImage2D(...arguments)}catch(I){We("WebGLState:",I)}}function Ue(){try{i.compressedTexSubImage3D(...arguments)}catch(I){We("WebGLState:",I)}}function Ge(){try{i.texStorage2D(...arguments)}catch(I){We("WebGLState:",I)}}function P(){try{i.texStorage3D(...arguments)}catch(I){We("WebGLState:",I)}}function w(){try{i.texImage2D(...arguments)}catch(I){We("WebGLState:",I)}}function W(){try{i.texImage3D(...arguments)}catch(I){We("WebGLState:",I)}}function oe(I){return d[I]!==void 0?d[I]:i.getParameter(I)}function te(I,Q){d[I]!==Q&&(i.pixelStorei(I,Q),d[I]=Q)}function de(I){V.equals(I)===!1&&(i.scissor(I.x,I.y,I.z,I.w),V.copy(I))}function pe(I){se.equals(I)===!1&&(i.viewport(I.x,I.y,I.z,I.w),se.copy(I))}function $(I,Q){let Y=c.get(Q);Y===void 0&&(Y=new WeakMap,c.set(Q,Y));let ve=Y.get(I);ve===void 0&&(ve=i.getUniformBlockIndex(Q,I.name),i.uniformBlockBinding(Q,ve,ve),Y.set(I,ve))}function Z(I,Q,Y){const fe=c.get(Q).get(I);l[fe]!==Y&&(i.bindBufferBase(i.UNIFORM_BUFFER,fe,Y),l[fe]=Y)}function ue(){i.disable(i.BLEND),i.disable(i.CULL_FACE),i.disable(i.DEPTH_TEST),i.disable(i.POLYGON_OFFSET_FILL),i.disable(i.SCISSOR_TEST),i.disable(i.STENCIL_TEST),i.disable(i.SAMPLE_ALPHA_TO_COVERAGE),i.blendEquation(i.FUNC_ADD),i.blendFunc(i.ONE,i.ZERO),i.blendFuncSeparate(i.ONE,i.ZERO,i.ONE,i.ZERO),i.blendColor(0,0,0,0),i.colorMask(!0,!0,!0,!0),i.clearColor(0,0,0,0),i.depthMask(!0),i.depthFunc(i.LESS),r.setReversed(!1),i.clearDepth(1),i.stencilMask(4294967295),i.stencilFunc(i.ALWAYS,0,4294967295),i.stencilOp(i.KEEP,i.KEEP,i.KEEP),i.clearStencil(0),i.cullFace(i.BACK),i.frontFace(i.CCW),i.polygonOffset(0,0),i.activeTexture(i.TEXTURE0),i.bindFramebuffer(i.FRAMEBUFFER,null),i.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),i.bindFramebuffer(i.READ_FRAMEBUFFER,null),i.useProgram(null),i.lineWidth(1),i.scissor(0,0,i.canvas.width,i.canvas.height),i.viewport(0,0,i.canvas.width,i.canvas.height),i.pixelStorei(i.PACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,!1),i.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),i.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,i.BROWSER_DEFAULT_WEBGL),i.pixelStorei(i.PACK_ROW_LENGTH,0),i.pixelStorei(i.PACK_SKIP_PIXELS,0),i.pixelStorei(i.PACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_ROW_LENGTH,0),i.pixelStorei(i.UNPACK_IMAGE_HEIGHT,0),i.pixelStorei(i.UNPACK_SKIP_PIXELS,0),i.pixelStorei(i.UNPACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_SKIP_IMAGES,0),h={},d={},j=null,ee={},u={},l={},f=new WeakMap,g=[],b=null,m=!1,p=null,x=null,y=null,v=null,S=null,T=null,_=null,M=new Ie(0,0,0),D=0,A=!1,R=null,L=null,F=null,C=null,k=null,V.set(0,0,i.canvas.width,i.canvas.height),se.set(0,0,i.canvas.width,i.canvas.height),a.reset(),r.reset(),o.reset()}return{buffers:{color:a,depth:r,stencil:o},enable:le,disable:_e,bindFramebuffer:ne,drawBuffers:ie,useProgram:ae,setBlending:He,setMaterial:Ve,setFlipSided:lt,setCullFace:je,setLineWidth:an,setPolygonOffset:Et,setScissorTest:Gt,activeTexture:Ht,bindTexture:Vt,unbindTexture:B,compressedTexImage2D:Mt,compressedTexImage3D:ht,texImage2D:w,texImage3D:W,pixelStorei:te,getParameter:oe,updateUBOMapping:$,uniformBlockBinding:Z,texStorage2D:Ge,texStorage3D:P,texSubImage2D:ft,texSubImage3D:ge,compressedTexSubImage2D:At,compressedTexSubImage3D:Ue,scissor:de,viewport:pe,reset:ue}}function t2(i,e,t,n,s,a,r){const o=e.has("WEBGL_multisampled_render_to_texture")?e.get("WEBGL_multisampled_render_to_texture"):null,l=typeof navigator>"u"?!1:/OculusBrowser/g.test(navigator.userAgent),c=new Ee,h=new WeakMap,d=new Set;let u;const f=new WeakMap,g=new Set,b=new FinalizationRegistry(P=>g.delete(P));let m=!1;try{m=typeof OffscreenCanvas<"u"&&new OffscreenCanvas(1,1).getContext("2d")!==null}catch{}function p(P,w){return m?new OffscreenCanvas(P,w):Cr("canvas")}function x(P,w,W){let oe=1;const te=Ge(P);if((te.width>W||te.height>W)&&(oe=W/Math.max(te.width,te.height)),oe<1)if(typeof HTMLImageElement<"u"&&P instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&P instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&P instanceof ImageBitmap||typeof VideoFrame<"u"&&P instanceof VideoFrame){const de=Math.floor(oe*te.width),pe=Math.floor(oe*te.height);u===void 0&&(u=p(de,pe));const $=w?p(de,pe):u;return $.width=de,$.height=pe,$.getContext("2d").drawImage(P,0,0,de,pe),Ne("WebGLRenderer: Texture has been resized from ("+te.width+"x"+te.height+") to ("+de+"x"+pe+")."),$}else return"data"in P&&Ne("WebGLRenderer: Image in DataTexture is too big ("+te.width+"x"+te.height+")."),P;return P}function y(P){return P.generateMipmaps}function v(P){i.generateMipmap(P)}function S(P){return P.isWebGLCubeRenderTarget?i.TEXTURE_CUBE_MAP:P.isWebGL3DRenderTarget?i.TEXTURE_3D:P.isWebGLArrayRenderTarget||P.isCompressedArrayTexture?i.TEXTURE_2D_ARRAY:i.TEXTURE_2D}function T(P,w,W,oe,te,de=!1){if(P!==null){if(i[P]!==void 0)return i[P];Ne("WebGLRenderer: Attempt to use non-existing WebGL internal format '"+P+"'")}let pe;oe&&(pe=e.get("EXT_texture_norm16"),pe||Ne("WebGLRenderer: Unable to use normalized textures without EXT_texture_norm16 extension"));let $=w;if(w===i.RED&&(W===i.FLOAT&&($=i.R32F),W===i.HALF_FLOAT&&($=i.R16F),W===i.UNSIGNED_BYTE&&($=i.R8),W===i.UNSIGNED_SHORT&&pe&&($=pe.R16_EXT),W===i.SHORT&&pe&&($=pe.R16_SNORM_EXT)),w===i.RED_INTEGER&&(W===i.UNSIGNED_BYTE&&($=i.R8UI),W===i.UNSIGNED_SHORT&&($=i.R16UI),W===i.UNSIGNED_INT&&($=i.R32UI),W===i.BYTE&&($=i.R8I),W===i.SHORT&&($=i.R16I),W===i.INT&&($=i.R32I)),w===i.RG&&(W===i.FLOAT&&($=i.RG32F),W===i.HALF_FLOAT&&($=i.RG16F),W===i.UNSIGNED_BYTE&&($=i.RG8),W===i.UNSIGNED_SHORT&&pe&&($=pe.RG16_EXT),W===i.SHORT&&pe&&($=pe.RG16_SNORM_EXT)),w===i.RG_INTEGER&&(W===i.UNSIGNED_BYTE&&($=i.RG8UI),W===i.UNSIGNED_SHORT&&($=i.RG16UI),W===i.UNSIGNED_INT&&($=i.RG32UI),W===i.BYTE&&($=i.RG8I),W===i.SHORT&&($=i.RG16I),W===i.INT&&($=i.RG32I)),w===i.RGB_INTEGER&&(W===i.UNSIGNED_BYTE&&($=i.RGB8UI),W===i.UNSIGNED_SHORT&&($=i.RGB16UI),W===i.UNSIGNED_INT&&($=i.RGB32UI),W===i.BYTE&&($=i.RGB8I),W===i.SHORT&&($=i.RGB16I),W===i.INT&&($=i.RGB32I)),w===i.RGBA_INTEGER&&(W===i.UNSIGNED_BYTE&&($=i.RGBA8UI),W===i.UNSIGNED_SHORT&&($=i.RGBA16UI),W===i.UNSIGNED_INT&&($=i.RGBA32UI),W===i.BYTE&&($=i.RGBA8I),W===i.SHORT&&($=i.RGBA16I),W===i.INT&&($=i.RGBA32I)),w===i.RGB&&(W===i.UNSIGNED_SHORT&&pe&&($=pe.RGB16_EXT),W===i.SHORT&&pe&&($=pe.RGB16_SNORM_EXT),W===i.UNSIGNED_INT_5_9_9_9_REV&&($=i.RGB9_E5),W===i.UNSIGNED_INT_10F_11F_11F_REV&&($=i.R11F_G11F_B10F)),w===i.RGBA){const Z=de?sl:st.getTransfer(te);W===i.FLOAT&&($=i.RGBA32F),W===i.HALF_FLOAT&&($=i.RGBA16F),W===i.UNSIGNED_BYTE&&($=Z===_t?i.SRGB8_ALPHA8:i.RGBA8),W===i.UNSIGNED_SHORT&&pe&&($=pe.RGBA16_EXT),W===i.SHORT&&pe&&($=pe.RGBA16_SNORM_EXT),W===i.UNSIGNED_SHORT_4_4_4_4&&($=i.RGBA4),W===i.UNSIGNED_SHORT_5_5_5_1&&($=i.RGB5_A1)}return($===i.R16F||$===i.R32F||$===i.RG16F||$===i.RG32F||$===i.RGBA16F||$===i.RGBA32F)&&e.get("EXT_color_buffer_float"),$}function _(P,w){let W;return P?w===null||w===Si||w===Fs?W=i.DEPTH24_STENCIL8:w===wn?W=i.DEPTH32F_STENCIL8:w===Tr&&(W=i.DEPTH24_STENCIL8,Ne("DepthTexture: 16 bit depth attachment is not supported with stencil. Using 24-bit attachment.")):w===null||w===Si||w===Fs?W=i.DEPTH_COMPONENT24:w===wn?W=i.DEPTH_COMPONENT32F:w===Tr&&(W=i.DEPTH_COMPONENT16),W}function M(P,w){return y(P)===!0||P.isFramebufferTexture&&P.minFilter!==Ft&&P.minFilter!==Nt?Math.log2(Math.max(w.width,w.height))+1:P.mipmaps.length>0?P.mipmaps.length:P.isCompressedTexture&&Array.isArray(P.image)?w.mipmaps.length:1}function D(P){const w=new WeakRef(P);n.get(P).__ref=w,g.add(w),b.register(P,w,w)}function A(P){const w=n.get(P).__ref;w!==void 0&&(g.delete(w),b.unregister(w))}function R(P){F(P.target)}function L(P){C(P.target)}function F(P){P.removeEventListener("dispose",R),A(P),z(P),P.isVideoTexture&&h.delete(P),P.isHTMLTexture&&d.delete(P)}function C(P){P.removeEventListener("dispose",L),A(P),J(P)}function k(){for(const P of g){const w=P.deref();w!==void 0&&(w.isRenderTarget===!0?C(w):F(w))}g.clear(),d.clear()}function z(P){const w=n.get(P);if(w.__webglInit===void 0)return;const W=P.source,oe=f.get(W);if(oe){const te=oe[w.__cacheKey];te.usedTimes--,te.usedTimes===0&&H(P),Object.keys(oe).length===0&&f.delete(W)}n.remove(P)}function H(P){const w=n.get(P);i.deleteTexture(w.__webglTexture);const W=P.source,oe=f.get(W);delete oe[w.__cacheKey],r.memory.textures--}function J(P){const w=n.get(P);w.__depthDisposeCallback&&w.__depthDisposeCallback();const W=P.depthTexture;if(W&&W.renderTarget===P&&F(W),P.isWebGLCubeRenderTarget)for(let te=0;te<6;te++){if(Array.isArray(w.__webglFramebuffer[te]))for(let de=0;de<w.__webglFramebuffer[te].length;de++)i.deleteFramebuffer(w.__webglFramebuffer[te][de]);else i.deleteFramebuffer(w.__webglFramebuffer[te]);w.__webglDepthbuffer&&i.deleteRenderbuffer(w.__webglDepthbuffer[te])}else{if(Array.isArray(w.__webglFramebuffer))for(let te=0;te<w.__webglFramebuffer.length;te++)i.deleteFramebuffer(w.__webglFramebuffer[te]);else i.deleteFramebuffer(w.__webglFramebuffer);if(w.__webglDepthbuffer&&i.deleteRenderbuffer(w.__webglDepthbuffer),w.__webglMultisampledFramebuffer&&i.deleteFramebuffer(w.__webglMultisampledFramebuffer),w.__webglColorRenderbuffer)for(let te=0;te<w.__webglColorRenderbuffer.length;te++)w.__webglColorRenderbuffer[te]&&i.deleteRenderbuffer(w.__webglColorRenderbuffer[te]);w.__webglDepthRenderbuffer&&i.deleteRenderbuffer(w.__webglDepthRenderbuffer)}const oe=P.textures;for(let te=0,de=oe.length;te<de;te++){const pe=n.get(oe[te]);pe.__webglTexture&&(i.deleteTexture(pe.__webglTexture),r.memory.textures--),n.remove(oe[te])}n.remove(P)}let G=0;function j(){G=0}function ee(){return G}function he(P){G=P}function re(){const P=G;return P>=s.maxTextures&&Ne("WebGLTextures: Trying to use "+(P+1)+" texture units while this GPU supports only "+s.maxTextures),G+=1,P}function V(P){const w=[];return w.push(P.wrapS),w.push(P.wrapT),w.push(P.wrapR||0),w.push(P.magFilter),w.push(P.minFilter),w.push(P.anisotropy),w.push(P.internalFormat),w.push(P.format),w.push(P.type),w.push(P.generateMipmaps),w.push(P.mipmapsAutoUpdate),w.push(P.premultiplyAlpha),w.push(P.flipY),w.push(P.unpackAlignment),w.push(P.colorSpace),w.join()}function se(P,w){const W=n.get(P);if(P.isVideoTexture&&At(P),P.isRenderTargetTexture===!1&&P.isExternalTexture!==!0&&P.version>0&&W.__version!==P.version){const oe=P.image;if(oe===null)Ne("WebGLRenderer: Texture marked for update but no image data found.");else if(oe.complete===!1)Ne("WebGLRenderer: Texture marked for update but image is incomplete");else{Ve(W,P,w);return}}else P.isExternalTexture&&(W.__webglTexture=P.sourceTexture?P.sourceTexture:null);t.bindTexture(i.TEXTURE_2D,W.__webglTexture,i.TEXTURE0+w)}function me(P,w){const W=n.get(P);if(P.isRenderTargetTexture===!1&&P.version>0&&W.__version!==P.version){Ve(W,P,w);return}else P.isExternalTexture&&(W.__webglTexture=P.sourceTexture?P.sourceTexture:null);t.bindTexture(i.TEXTURE_2D_ARRAY,W.__webglTexture,i.TEXTURE0+w)}function we(P,w){const W=n.get(P);if(P.isRenderTargetTexture===!1&&P.version>0&&W.__version!==P.version){Ve(W,P,w);return}t.bindTexture(i.TEXTURE_3D,W.__webglTexture,i.TEXTURE0+w)}function le(P,w){const W=n.get(P);if(P.version>0&&W.__version!==P.version){lt(W,P,w);return}t.bindTexture(i.TEXTURE_CUBE_MAP,W.__webglTexture,i.TEXTURE0+w)}const _e={[Jn]:i.REPEAT,[Un]:i.CLAMP_TO_EDGE,[wr]:i.MIRRORED_REPEAT},ne={[Ft]:i.NEAREST,[Zp]:i.NEAREST_MIPMAP_NEAREST,[sr]:i.NEAREST_MIPMAP_LINEAR,[Nt]:i.LINEAR,[zo]:i.LINEAR_MIPMAP_NEAREST,[si]:i.LINEAR_MIPMAP_LINEAR},ie={[P1]:i.NEVER,[lm]:i.ALWAYS,[D1]:i.LESS,[rm]:i.LEQUAL,[L1]:i.EQUAL,[om]:i.GEQUAL,[I1]:i.GREATER,[N1]:i.NOTEQUAL};function ae(P,w){if(w.type===wn&&e.has("OES_texture_float_linear")===!1&&(w.magFilter===Nt||w.magFilter===zo||w.magFilter===sr||w.magFilter===si||w.minFilter===Nt||w.minFilter===zo||w.minFilter===sr||w.minFilter===si)&&Ne("WebGLRenderer: Unable to use linear filtering with floating point textures. OES_texture_float_linear not supported on this device."),i.texParameteri(P,i.TEXTURE_WRAP_S,_e[w.wrapS]),i.texParameteri(P,i.TEXTURE_WRAP_T,_e[w.wrapT]),(P===i.TEXTURE_3D||P===i.TEXTURE_2D_ARRAY)&&i.texParameteri(P,i.TEXTURE_WRAP_R,_e[w.wrapR]),i.texParameteri(P,i.TEXTURE_MAG_FILTER,ne[w.magFilter]),i.texParameteri(P,i.TEXTURE_MIN_FILTER,ne[w.minFilter]),w.compareFunction&&(i.texParameteri(P,i.TEXTURE_COMPARE_MODE,i.COMPARE_REF_TO_TEXTURE),i.texParameteri(P,i.TEXTURE_COMPARE_FUNC,ie[w.compareFunction])),e.has("EXT_texture_filter_anisotropic")===!0){if(w.magFilter===Ft||w.minFilter!==sr&&w.minFilter!==si||w.type===wn&&e.has("OES_texture_float_linear")===!1)return;if(w.anisotropy>1||n.get(w).__currentAnisotropy){const W=e.get("EXT_texture_filter_anisotropic");i.texParameterf(P,W.TEXTURE_MAX_ANISOTROPY_EXT,Math.min(w.anisotropy,s.getMaxAnisotropy())),n.get(w).__currentAnisotropy=w.anisotropy}}}function Fe(P,w){let W=!1;P.__webglInit===void 0&&(P.__webglInit=!0,w.addEventListener("dispose",R),D(w));const oe=w.source;let te=f.get(oe);te===void 0&&(te={},f.set(oe,te));const de=V(w);if(de!==P.__cacheKey){te[de]===void 0&&(te[de]={texture:i.createTexture(),usedTimes:0},r.memory.textures++,W=!0),te[de].usedTimes++;const pe=te[P.__cacheKey];pe!==void 0&&(te[P.__cacheKey].usedTimes--,pe.usedTimes===0&&H(w)),P.__cacheKey=de,P.__webglTexture=te[de].texture}return W}function De(P,w,W){return Math.floor(Math.floor(P/W)/w)}function He(P,w,W,oe){const de=P.updateRanges;if(de.length===0)t.texSubImage2D(i.TEXTURE_2D,0,0,0,w.width,w.height,W,oe,w.data);else{de.sort((I,Q)=>I.start-Q.start);let pe=0;for(let I=1;I<de.length;I++){const Q=de[pe],Y=de[I],ve=Q.start+Q.count,fe=De(Y.start,w.width,4),be=De(Q.start,w.width,4);Y.start<=ve+1&&fe===be&&De(Y.start+Y.count-1,w.width,4)===fe?Q.count=Math.max(Q.count,Y.start+Y.count-Q.start):(++pe,de[pe]=Y)}de.length=pe+1;const $=t.getParameter(i.UNPACK_ROW_LENGTH),Z=t.getParameter(i.UNPACK_SKIP_PIXELS),ue=t.getParameter(i.UNPACK_SKIP_ROWS);t.pixelStorei(i.UNPACK_ROW_LENGTH,w.width);for(let I=0,Q=de.length;I<Q;I++){const Y=de[I],ve=Math.floor(Y.start/4),fe=Math.ceil(Y.count/4),be=ve%w.width,Oe=Math.floor(ve/w.width),Ze=fe,ce=1;t.pixelStorei(i.UNPACK_SKIP_PIXELS,be),t.pixelStorei(i.UNPACK_SKIP_ROWS,Oe),t.texSubImage2D(i.TEXTURE_2D,0,be,Oe,Ze,ce,W,oe,w.data)}P.clearUpdateRanges(),t.pixelStorei(i.UNPACK_ROW_LENGTH,$),t.pixelStorei(i.UNPACK_SKIP_PIXELS,Z),t.pixelStorei(i.UNPACK_SKIP_ROWS,ue)}}function Ve(P,w,W){let oe=i.TEXTURE_2D;(w.isDataArrayTexture||w.isCompressedArrayTexture)&&(oe=i.TEXTURE_2D_ARRAY),w.isData3DTexture&&(oe=i.TEXTURE_3D);const te=Fe(P,w),de=w.source;t.bindTexture(oe,P.__webglTexture,i.TEXTURE0+W);const pe=n.get(de);if(de.version!==pe.__version||te===!0){if(t.activeTexture(i.TEXTURE0+W),(typeof ImageBitmap<"u"&&w.image instanceof ImageBitmap)===!1){const ce=st.getPrimaries(st.workingColorSpace),ze=w.colorSpace===rs?null:st.getPrimaries(w.colorSpace),Je=w.colorSpace===rs||ce===ze?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,w.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,w.premultiplyAlpha),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,Je)}t.pixelStorei(i.UNPACK_ALIGNMENT,w.unpackAlignment);let Z=x(w.image,!1,s.maxTextureSize);Z=Ue(w,Z);const ue=a.convert(w.format,w.colorSpace),I=a.convert(w.type);let Q=T(w.internalFormat,ue,I,w.normalized,w.colorSpace,w.isVideoTexture);ae(oe,w);let Y;const ve=w.mipmaps,fe=w.isVideoTexture!==!0,be=pe.__version===void 0||te===!0,Oe=de.dataReady,Ze=M(w,Z);if(w.isDepthTexture)Q=_(w.format===Hi,w.type),be&&(fe?t.texStorage2D(i.TEXTURE_2D,1,Q,Z.width,Z.height):t.texImage2D(i.TEXTURE_2D,0,Q,Z.width,Z.height,0,ue,I,null));else if(w.isDataTexture)if(ve.length>0){fe&&be&&t.texStorage2D(i.TEXTURE_2D,Ze,Q,ve[0].width,ve[0].height);for(let ce=0,ze=ve.length;ce<ze;ce++)Y=ve[ce],fe?Oe&&t.texSubImage2D(i.TEXTURE_2D,ce,0,0,Y.width,Y.height,ue,I,Y.data):t.texImage2D(i.TEXTURE_2D,ce,Q,Y.width,Y.height,0,ue,I,Y.data);w.generateMipmaps=!1}else fe?(be&&t.texStorage2D(i.TEXTURE_2D,Ze,Q,Z.width,Z.height),Oe&&He(w,Z,ue,I)):t.texImage2D(i.TEXTURE_2D,0,Q,Z.width,Z.height,0,ue,I,Z.data);else if(w.isCompressedTexture)if(w.isCompressedArrayTexture){fe&&be&&t.texStorage3D(i.TEXTURE_2D_ARRAY,Ze,Q,ve[0].width,ve[0].height,Z.depth);for(let ce=0,ze=ve.length;ce<ze;ce++)if(Y=ve[ce],w.format!==Xn)if(ue!==null)if(fe){if(Oe)if(w.layerUpdates.size>0){const Je=gf(Y.width,Y.height,w.format,w.type);for(const Se of w.layerUpdates){const bt=Y.data.subarray(Se*Je/Y.data.BYTES_PER_ELEMENT,(Se+1)*Je/Y.data.BYTES_PER_ELEMENT);t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,ce,0,0,Se,Y.width,Y.height,1,ue,bt)}}else t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,ce,0,0,0,Y.width,Y.height,Z.depth,ue,Y.data)}else t.compressedTexImage3D(i.TEXTURE_2D_ARRAY,ce,Q,Y.width,Y.height,Z.depth,0,Y.data,0,0);else Ne("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()");else fe?Oe&&t.texSubImage3D(i.TEXTURE_2D_ARRAY,ce,0,0,0,Y.width,Y.height,Z.depth,ue,I,Y.data):t.texImage3D(i.TEXTURE_2D_ARRAY,ce,Q,Y.width,Y.height,Z.depth,0,ue,I,Y.data);w.layerUpdates.size>0&&w.clearLayerUpdates()}else{fe&&be&&t.texStorage2D(i.TEXTURE_2D,Ze,Q,ve[0].width,ve[0].height);for(let ce=0,ze=ve.length;ce<ze;ce++)Y=ve[ce],w.format!==Xn?ue!==null?fe?Oe&&t.compressedTexSubImage2D(i.TEXTURE_2D,ce,0,0,Y.width,Y.height,ue,Y.data):t.compressedTexImage2D(i.TEXTURE_2D,ce,Q,Y.width,Y.height,0,Y.data):Ne("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()"):fe?Oe&&t.texSubImage2D(i.TEXTURE_2D,ce,0,0,Y.width,Y.height,ue,I,Y.data):t.texImage2D(i.TEXTURE_2D,ce,Q,Y.width,Y.height,0,ue,I,Y.data)}else if(w.isDataArrayTexture)if(fe){if(be&&t.texStorage3D(i.TEXTURE_2D_ARRAY,Ze,Q,Z.width,Z.height,Z.depth),Oe)if(w.layerUpdates.size>0){const ce=gf(Z.width,Z.height,w.format,w.type);for(const ze of w.layerUpdates){const Je=Z.data.subarray(ze*ce/Z.data.BYTES_PER_ELEMENT,(ze+1)*ce/Z.data.BYTES_PER_ELEMENT);t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,ze,Z.width,Z.height,1,ue,I,Je)}w.clearLayerUpdates()}else t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,0,Z.width,Z.height,Z.depth,ue,I,Z.data)}else t.texImage3D(i.TEXTURE_2D_ARRAY,0,Q,Z.width,Z.height,Z.depth,0,ue,I,Z.data);else if(w.isData3DTexture)fe?(be&&t.texStorage3D(i.TEXTURE_3D,Ze,Q,Z.width,Z.height,Z.depth),Oe&&t.texSubImage3D(i.TEXTURE_3D,0,0,0,0,Z.width,Z.height,Z.depth,ue,I,Z.data)):t.texImage3D(i.TEXTURE_3D,0,Q,Z.width,Z.height,Z.depth,0,ue,I,Z.data);else if(w.isFramebufferTexture){if(be)if(fe)t.texStorage2D(i.TEXTURE_2D,Ze,Q,Z.width,Z.height);else{let ce=Z.width,ze=Z.height;for(let Je=0;Je<Ze;Je++)t.texImage2D(i.TEXTURE_2D,Je,Q,ce,ze,0,ue,I,null),ce>>=1,ze>>=1}}else if(w.isHTMLTexture){if("texElementImage2D"in i){const ce=i.canvas;if(ce.hasAttribute("layoutsubtree")||ce.setAttribute("layoutsubtree","true"),Z.parentNode!==ce){ce.appendChild(Z),d.add(w),ce.onpaint=ze=>{const Je=ze.changedElements;for(const Se of d)Je.includes(Se.image)&&(Se.needsUpdate=!0)},ce.requestPaint();return}if(i.texElementImage2D.length===3)i.texElementImage2D(i.TEXTURE_2D,i.RGBA8,Z);else{const Je=i.RGBA,Se=i.RGBA,bt=i.UNSIGNED_BYTE;i.texElementImage2D(i.TEXTURE_2D,0,Je,Se,bt,Z)}i.texParameteri(i.TEXTURE_2D,i.TEXTURE_MIN_FILTER,i.LINEAR),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_S,i.CLAMP_TO_EDGE),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_T,i.CLAMP_TO_EDGE)}}else if(ve.length>0){if(fe&&be){const ce=Ge(ve[0]);t.texStorage2D(i.TEXTURE_2D,Ze,Q,ce.width,ce.height)}for(let ce=0,ze=ve.length;ce<ze;ce++)Y=ve[ce],fe?Oe&&t.texSubImage2D(i.TEXTURE_2D,ce,0,0,ue,I,Y):t.texImage2D(i.TEXTURE_2D,ce,Q,ue,I,Y);w.generateMipmaps=!1}else if(fe){if(be){const ce=Ge(Z);t.texStorage2D(i.TEXTURE_2D,Ze,Q,ce.width,ce.height)}Oe&&t.texSubImage2D(i.TEXTURE_2D,0,0,0,ue,I,Z)}else t.texImage2D(i.TEXTURE_2D,0,Q,ue,I,Z);y(w)&&w.mipmapsAutoUpdate===!0&&v(oe),pe.__version=de.version,w.onUpdate&&w.onUpdate(w)}P.__version=w.version}function lt(P,w,W){if(w.image.length!==6)return;const oe=Fe(P,w),te=w.source;t.bindTexture(i.TEXTURE_CUBE_MAP,P.__webglTexture,i.TEXTURE0+W);const de=n.get(te);if(te.version!==de.__version||oe===!0){t.activeTexture(i.TEXTURE0+W);const pe=st.getPrimaries(st.workingColorSpace),$=w.colorSpace===rs?null:st.getPrimaries(w.colorSpace),Z=w.colorSpace===rs||pe===$?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,w.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,w.premultiplyAlpha),t.pixelStorei(i.UNPACK_ALIGNMENT,w.unpackAlignment),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,Z);const ue=w.isCompressedTexture||w.image[0].isCompressedTexture,I=w.image[0]&&w.image[0].isDataTexture,Q=[];for(let Se=0;Se<6;Se++)!ue&&!I?Q[Se]=x(w.image[Se],!0,s.maxCubemapSize):Q[Se]=I?w.image[Se].image:w.image[Se],Q[Se]=Ue(w,Q[Se]);const Y=Q[0],ve=a.convert(w.format,w.colorSpace),fe=a.convert(w.type);let be=T(w.internalFormat,ve,fe,w.normalized,w.colorSpace);const Oe=w.isVideoTexture!==!0,Ze=de.__version===void 0||oe===!0,ce=te.dataReady;let ze=M(w,Y);ae(i.TEXTURE_CUBE_MAP,w);let Je;if(w.isDepthTexture){if(be=_(w.format===Hi,w.type),Ze)if(Oe)t.texStorage2D(i.TEXTURE_CUBE_MAP,1,be,Y.width,Y.height);else for(let Se=0;Se<6;Se++)t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,0,be,Y.width,Y.height,0,ve,fe,null)}else if(ue){Oe&&Ze&&t.texStorage2D(i.TEXTURE_CUBE_MAP,ze,be,Y.width,Y.height);for(let Se=0;Se<6;Se++){Je=Q[Se].mipmaps;for(let bt=0;bt<Je.length;bt++){const Jt=Je[bt];w.format!==Xn?ve!==null?Oe?ce&&t.compressedTexSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt,0,0,Jt.width,Jt.height,ve,Jt.data):t.compressedTexImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt,be,Jt.width,Jt.height,0,Jt.data):Ne("WebGLRenderer: Attempt to load unsupported compressed texture format in .setTextureCube()"):Oe?ce&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt,0,0,Jt.width,Jt.height,ve,fe,Jt.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt,be,Jt.width,Jt.height,0,ve,fe,Jt.data)}}}else{if(Je=w.mipmaps,Oe&&Ze){Je.length>0&&ze++;const Se=Ge(Q[0]);t.texStorage2D(i.TEXTURE_CUBE_MAP,ze,be,Se.width,Se.height)}for(let Se=0;Se<6;Se++)if(I){Oe?ce&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,0,0,0,Q[Se].width,Q[Se].height,ve,fe,Q[Se].data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,0,be,Q[Se].width,Q[Se].height,0,ve,fe,Q[Se].data);for(let bt=0;bt<Je.length;bt++){const ji=Je[bt].image[Se].image;Oe?ce&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt+1,0,0,ji.width,ji.height,ve,fe,ji.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt+1,be,ji.width,ji.height,0,ve,fe,ji.data)}}else{Oe?ce&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,0,0,0,ve,fe,Q[Se]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,0,be,ve,fe,Q[Se]);for(let bt=0;bt<Je.length;bt++){const Jt=Je[bt];Oe?ce&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt+1,0,0,ve,fe,Jt.image[Se]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+Se,bt+1,be,ve,fe,Jt.image[Se])}}}y(w)&&w.mipmapsAutoUpdate===!0&&v(i.TEXTURE_CUBE_MAP),de.__version=te.version,w.onUpdate&&w.onUpdate(w)}P.__version=w.version}function je(P,w,W,oe,te,de){const pe=a.convert(W.format,W.colorSpace),$=a.convert(W.type),Z=T(W.internalFormat,pe,$,W.normalized,W.colorSpace),ue=n.get(w),I=n.get(W);if(I.__renderTarget=w,!ue.__hasExternalTextures){const Q=Math.max(1,w.width>>de),Y=Math.max(1,w.height>>de);te===i.TEXTURE_3D||te===i.TEXTURE_2D_ARRAY?t.texImage3D(te,de,Z,Q,Y,w.depth,0,pe,$,null):t.texImage2D(te,de,Z,Q,Y,0,pe,$,null)}t.bindFramebuffer(i.FRAMEBUFFER,P),ge(w)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,oe,te,I.__webglTexture,0,ft(w)):(te===i.TEXTURE_2D||te>=i.TEXTURE_CUBE_MAP_POSITIVE_X&&te<=i.TEXTURE_CUBE_MAP_NEGATIVE_Z)&&i.framebufferTexture2D(i.FRAMEBUFFER,oe,te,I.__webglTexture,de),t.bindFramebuffer(i.FRAMEBUFFER,null)}function an(P,w,W){if(i.bindRenderbuffer(i.RENDERBUFFER,P),w.depthBuffer){const oe=w.depthTexture,te=oe&&oe.isDepthTexture?oe.type:null,de=_(w.stencilBuffer,te),pe=w.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;ge(w)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,ft(w),de,w.width,w.height):W?i.renderbufferStorageMultisample(i.RENDERBUFFER,ft(w),de,w.width,w.height):i.renderbufferStorage(i.RENDERBUFFER,de,w.width,w.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,pe,i.RENDERBUFFER,P)}else{const oe=w.textures;for(let te=0;te<oe.length;te++){const de=oe[te],pe=a.convert(de.format,de.colorSpace),$=a.convert(de.type),Z=T(de.internalFormat,pe,$,de.normalized,de.colorSpace);ge(w)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,ft(w),Z,w.width,w.height):W?i.renderbufferStorageMultisample(i.RENDERBUFFER,ft(w),Z,w.width,w.height):i.renderbufferStorage(i.RENDERBUFFER,Z,w.width,w.height)}}i.bindRenderbuffer(i.RENDERBUFFER,null)}function Et(P,w,W){const oe=w.isWebGLCubeRenderTarget===!0;if(t.bindFramebuffer(i.FRAMEBUFFER,P),!(w.depthTexture&&w.depthTexture.isDepthTexture))throw new Error("THREE.WebGLTextures: renderTarget.depthTexture must be an instance of THREE.DepthTexture.");const te=n.get(w.depthTexture);te.__renderTarget=w;const de=oe?w.depthTexture.image[0]:w.depthTexture.image;(!te.__webglTexture||de.width!==w.width||de.height!==w.height)&&(de.width=w.width,de.height=w.height,w.depthTexture.needsUpdate=!0),oe?le(w.depthTexture,0):se(w.depthTexture,0);const pe=te.__webglTexture,$=ft(w),Z=oe?i.TEXTURE_CUBE_MAP_POSITIVE_X+W:i.TEXTURE_2D,ue=w.depthTexture.format===Hi?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;if(w.depthTexture.format===cs)ge(w)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ue,Z,pe,0,$):i.framebufferTexture2D(i.FRAMEBUFFER,ue,Z,pe,0);else if(w.depthTexture.format===Hi)ge(w)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ue,Z,pe,0,$):i.framebufferTexture2D(i.FRAMEBUFFER,ue,Z,pe,0);else throw new Error("THREE.WebGLTextures: Unknown depthTexture format.")}function Gt(P){const w=n.get(P),W=P.isWebGLCubeRenderTarget===!0;if(w.__boundDepthTexture!==P.depthTexture){const oe=P.depthTexture;if(w.__depthDisposeCallback&&w.__depthDisposeCallback(),oe){const te=()=>{delete w.__boundDepthTexture,delete w.__depthDisposeCallback,oe.removeEventListener("dispose",te)};oe.addEventListener("dispose",te),w.__depthDisposeCallback=te}w.__boundDepthTexture=oe}if(P.depthTexture&&!w.__autoAllocateDepthBuffer)if(W)for(let oe=0;oe<6;oe++)Et(w.__webglFramebuffer[oe],P,oe);else P.texture.mipmaps.length>0?Et(w.__webglFramebuffer[0],P,0):Et(w.__webglFramebuffer,P,0);else if(W){w.__webglDepthbuffer=[];for(let oe=0;oe<6;oe++)if(t.bindFramebuffer(i.FRAMEBUFFER,w.__webglFramebuffer[oe]),w.__webglDepthbuffer[oe]===void 0)w.__webglDepthbuffer[oe]=i.createRenderbuffer(),an(w.__webglDepthbuffer[oe],P,!1);else{const te=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,de=w.__webglDepthbuffer[oe];i.bindRenderbuffer(i.RENDERBUFFER,de),i.framebufferRenderbuffer(i.FRAMEBUFFER,te,i.RENDERBUFFER,de)}}else if(P.texture.mipmaps.length>0?t.bindFramebuffer(i.FRAMEBUFFER,w.__webglFramebuffer[0]):t.bindFramebuffer(i.FRAMEBUFFER,w.__webglFramebuffer),w.__webglDepthbuffer===void 0)w.__webglDepthbuffer=i.createRenderbuffer(),an(w.__webglDepthbuffer,P,!1);else{const te=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,de=w.__webglDepthbuffer;i.bindRenderbuffer(i.RENDERBUFFER,de),i.framebufferRenderbuffer(i.FRAMEBUFFER,te,i.RENDERBUFFER,de)}t.bindFramebuffer(i.FRAMEBUFFER,null)}function Ht(P,w,W){const oe=n.get(P);w!==void 0&&je(oe.__webglFramebuffer,P,P.texture,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,0),W!==void 0&&Gt(P)}function Vt(P){const w=P.texture,W=n.get(P),oe=n.get(w);P.addEventListener("dispose",L),D(P);const te=P.textures,de=P.isWebGLCubeRenderTarget===!0,pe=te.length>1;if(pe||(oe.__webglTexture===void 0&&(oe.__webglTexture=i.createTexture()),oe.__version=w.version,r.memory.textures++),de){W.__webglFramebuffer=[];for(let $=0;$<6;$++)if(w.mipmaps.length>0){W.__webglFramebuffer[$]=[];for(let Z=0;Z<w.mipmaps.length;Z++)W.__webglFramebuffer[$][Z]=i.createFramebuffer()}else W.__webglFramebuffer[$]=i.createFramebuffer()}else{if(w.mipmaps.length>0){W.__webglFramebuffer=[];for(let $=0;$<w.mipmaps.length;$++)W.__webglFramebuffer[$]=i.createFramebuffer()}else W.__webglFramebuffer=i.createFramebuffer();if(pe)for(let $=0,Z=te.length;$<Z;$++){const ue=n.get(te[$]);ue.__webglTexture===void 0&&(ue.__webglTexture=i.createTexture(),r.memory.textures++)}if(P.samples>0&&ge(P)===!1){W.__webglMultisampledFramebuffer=i.createFramebuffer(),W.__webglColorRenderbuffer=[],t.bindFramebuffer(i.FRAMEBUFFER,W.__webglMultisampledFramebuffer);for(let $=0;$<te.length;$++){const Z=te[$];W.__webglColorRenderbuffer[$]=i.createRenderbuffer(),i.bindRenderbuffer(i.RENDERBUFFER,W.__webglColorRenderbuffer[$]);const ue=a.convert(Z.format,Z.colorSpace),I=a.convert(Z.type),Q=T(Z.internalFormat,ue,I,Z.normalized,Z.colorSpace,P.isXRRenderTarget===!0),Y=ft(P);i.renderbufferStorageMultisample(i.RENDERBUFFER,Y,Q,P.width,P.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+$,i.RENDERBUFFER,W.__webglColorRenderbuffer[$])}i.bindRenderbuffer(i.RENDERBUFFER,null),P.depthBuffer&&(W.__webglDepthRenderbuffer=i.createRenderbuffer(),an(W.__webglDepthRenderbuffer,P,!0)),t.bindFramebuffer(i.FRAMEBUFFER,null)}}if(de){t.bindTexture(i.TEXTURE_CUBE_MAP,oe.__webglTexture),ae(i.TEXTURE_CUBE_MAP,w);for(let $=0;$<6;$++)if(w.mipmaps.length>0)for(let Z=0;Z<w.mipmaps.length;Z++)je(W.__webglFramebuffer[$][Z],P,w,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+$,Z);else je(W.__webglFramebuffer[$],P,w,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+$,0);y(w)?v(i.TEXTURE_CUBE_MAP):w.mipmaps.length>0&&i.texParameteri(i.TEXTURE_CUBE_MAP,i.TEXTURE_MAX_LEVEL,w.mipmaps.length-1),t.unbindTexture()}else if(pe){for(let $=0,Z=te.length;$<Z;$++){const ue=te[$],I=n.get(ue);let Q=i.TEXTURE_2D;(P.isWebGL3DRenderTarget||P.isWebGLArrayRenderTarget)&&(Q=P.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture(Q,I.__webglTexture),ae(Q,ue),je(W.__webglFramebuffer,P,ue,i.COLOR_ATTACHMENT0+$,Q,0),y(ue)&&v(Q)}t.unbindTexture()}else{let $=i.TEXTURE_2D;if((P.isWebGL3DRenderTarget||P.isWebGLArrayRenderTarget)&&($=P.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture($,oe.__webglTexture),ae($,w),w.mipmaps.length>0)for(let Z=0;Z<w.mipmaps.length;Z++)je(W.__webglFramebuffer[Z],P,w,i.COLOR_ATTACHMENT0,$,Z);else je(W.__webglFramebuffer,P,w,i.COLOR_ATTACHMENT0,$,0);y(w)?v($):w.mipmaps.length>0&&i.texParameteri($,i.TEXTURE_MAX_LEVEL,w.mipmaps.length-1),t.unbindTexture()}P.depthBuffer&&Gt(P)}function B(P){const w=P.textures;for(let W=0,oe=w.length;W<oe;W++){const te=w[W];if(y(te)&&te.mipmapsAutoUpdate===!0){const de=S(P),pe=n.get(te).__webglTexture;t.bindTexture(de,pe),v(de),t.unbindTexture()}}}const Mt=[];function ht(P){if(P.samples>0){if(ge(P)===!1){const w=P.textures,W=P.width,oe=P.height;let te=i.COLOR_BUFFER_BIT;const de=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,pe=n.get(P),$=w.length>1;if($)for(let ue=0;ue<w.length;ue++)t.bindFramebuffer(i.FRAMEBUFFER,pe.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ue,i.RENDERBUFFER,null),t.bindFramebuffer(i.FRAMEBUFFER,pe.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ue,i.TEXTURE_2D,null,0);t.bindFramebuffer(i.READ_FRAMEBUFFER,pe.__webglMultisampledFramebuffer),P.texture.mipmaps.length>0?t.bindFramebuffer(i.DRAW_FRAMEBUFFER,pe.__webglFramebuffer[0]):t.bindFramebuffer(i.DRAW_FRAMEBUFFER,pe.__webglFramebuffer);for(let ue=0;ue<w.length;ue++){if(P.resolveDepthBuffer&&(P.depthBuffer&&(te|=i.DEPTH_BUFFER_BIT),P.stencilBuffer&&P.resolveStencilBuffer&&(te|=i.STENCIL_BUFFER_BIT)),$){i.framebufferRenderbuffer(i.READ_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.RENDERBUFFER,pe.__webglColorRenderbuffer[ue]);const I=n.get(w[ue]).__webglTexture;i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,I,0)}i.blitFramebuffer(0,0,W,oe,0,0,W,oe,te,i.NEAREST),l===!0&&(Mt.length=0,Mt.push(i.COLOR_ATTACHMENT0+ue),P.depthBuffer&&P.storeMultisampledDepthBuffer===!1&&Mt.push(de),i.invalidateFramebuffer(i.READ_FRAMEBUFFER,Mt))}if(t.bindFramebuffer(i.READ_FRAMEBUFFER,null),t.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),$)for(let ue=0;ue<w.length;ue++){t.bindFramebuffer(i.FRAMEBUFFER,pe.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ue,i.RENDERBUFFER,pe.__webglColorRenderbuffer[ue]);const I=n.get(w[ue]).__webglTexture;t.bindFramebuffer(i.FRAMEBUFFER,pe.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ue,i.TEXTURE_2D,I,0)}t.bindFramebuffer(i.DRAW_FRAMEBUFFER,pe.__webglMultisampledFramebuffer)}else if(P.depthBuffer&&P.storeMultisampledDepthBuffer===!1&&l){const w=P.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;i.invalidateFramebuffer(i.DRAW_FRAMEBUFFER,[w])}}}function ft(P){return Math.min(s.maxSamples,P.samples)}function ge(P){const w=n.get(P);return P.samples>0&&e.has("WEBGL_multisampled_render_to_texture")===!0&&w.__useRenderToTexture!==!1}function At(P){const w=r.render.frame;h.get(P)!==w&&(h.set(P,w),P.update())}function Ue(P,w){const W=P.colorSpace,oe=P.format,te=P.type;return P.isCompressedTexture===!0||P.isVideoTexture===!0||W!==En&&W!==rs&&(st.getTransfer(W)===_t?(oe!==Xn||te!==Mn)&&Ne("WebGLTextures: sRGB encoded textures have to use RGBAFormat and UnsignedByteType."):We("WebGLTextures: Unsupported texture color space:",W)),w}function Ge(P){return typeof HTMLImageElement<"u"&&P instanceof HTMLImageElement?(c.width=P.naturalWidth||P.width,c.height=P.naturalHeight||P.height):typeof VideoFrame<"u"&&P instanceof VideoFrame?(c.width=P.displayWidth,c.height=P.displayHeight):(c.width=P.width,c.height=P.height),c}this.allocateTextureUnit=re,this.resetTextureUnits=j,this.getTextureUnits=ee,this.setTextureUnits=he,this.setTexture2D=se,this.setTexture2DArray=me,this.setTexture3D=we,this.setTextureCube=le,this.rebindTextures=Ht,this.setupRenderTarget=Vt,this.updateRenderTargetMipmap=B,this.updateMultisampleRenderTarget=ht,this.setupDepthRenderbuffer=Gt,this.setupFrameBufferTexture=je,this.useMultisampledRTT=ge,this.dispose=k}function n2(i,e){function t(n,s=rs){let a;const r=st.getTransfer(s);if(n===Mn)return i.UNSIGNED_BYTE;if(n===od)return i.UNSIGNED_SHORT_4_4_4_4;if(n===ld)return i.UNSIGNED_SHORT_5_5_5_1;if(n===tm)return i.UNSIGNED_INT_5_9_9_9_REV;if(n===nm)return i.UNSIGNED_INT_10F_11F_11F_REV;if(n===Qp)return i.BYTE;if(n===em)return i.SHORT;if(n===Tr)return i.UNSIGNED_SHORT;if(n===rd)return i.INT;if(n===Si)return i.UNSIGNED_INT;if(n===wn)return i.FLOAT;if(n===jt)return i.HALF_FLOAT;if(n===im)return i.ALPHA;if(n===sm)return i.RGB;if(n===Xn)return i.RGBA;if(n===cs)return i.DEPTH_COMPONENT;if(n===Hi)return i.DEPTH_STENCIL;if(n===cd)return i.RED;if(n===hd)return i.RED_INTEGER;if(n===Us)return i.RG;if(n===dd)return i.RG_INTEGER;if(n===ud)return i.RGBA_INTEGER;if(n===Go||n===Ho||n===Vo||n===Wo)if(r===_t)if(a=e.get("WEBGL_compressed_texture_s3tc_srgb"),a!==null){if(n===Go)return a.COMPRESSED_SRGB_S3TC_DXT1_EXT;if(n===Ho)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT;if(n===Vo)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT;if(n===Wo)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT}else return null;else if(a=e.get("WEBGL_compressed_texture_s3tc"),a!==null){if(n===Go)return a.COMPRESSED_RGB_S3TC_DXT1_EXT;if(n===Ho)return a.COMPRESSED_RGBA_S3TC_DXT1_EXT;if(n===Vo)return a.COMPRESSED_RGBA_S3TC_DXT3_EXT;if(n===Wo)return a.COMPRESSED_RGBA_S3TC_DXT5_EXT}else return null;if(n===eh||n===th||n===nh||n===ih)if(a=e.get("WEBGL_compressed_texture_pvrtc"),a!==null){if(n===eh)return a.COMPRESSED_RGB_PVRTC_4BPPV1_IMG;if(n===th)return a.COMPRESSED_RGB_PVRTC_2BPPV1_IMG;if(n===nh)return a.COMPRESSED_RGBA_PVRTC_4BPPV1_IMG;if(n===ih)return a.COMPRESSED_RGBA_PVRTC_2BPPV1_IMG}else return null;if(n===sh||n===ah||n===rh||n===oh||n===lh||n===tl||n===ch)if(a=e.get("WEBGL_compressed_texture_etc"),a!==null){if(n===sh||n===ah)return r===_t?a.COMPRESSED_SRGB8_ETC2:a.COMPRESSED_RGB8_ETC2;if(n===rh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ETC2_EAC:a.COMPRESSED_RGBA8_ETC2_EAC;if(n===oh)return a.COMPRESSED_R11_EAC;if(n===lh)return a.COMPRESSED_SIGNED_R11_EAC;if(n===tl)return a.COMPRESSED_RG11_EAC;if(n===ch)return a.COMPRESSED_SIGNED_RG11_EAC}else return null;if(n===hh||n===dh||n===uh||n===fh||n===ph||n===mh||n===gh||n===bh||n===_h||n===vh||n===xh||n===yh||n===Sh||n===Mh)if(a=e.get("WEBGL_compressed_texture_astc"),a!==null){if(n===hh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_4x4_KHR:a.COMPRESSED_RGBA_ASTC_4x4_KHR;if(n===dh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_5x4_KHR:a.COMPRESSED_RGBA_ASTC_5x4_KHR;if(n===uh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_5x5_KHR:a.COMPRESSED_RGBA_ASTC_5x5_KHR;if(n===fh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_6x5_KHR:a.COMPRESSED_RGBA_ASTC_6x5_KHR;if(n===ph)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_6x6_KHR:a.COMPRESSED_RGBA_ASTC_6x6_KHR;if(n===mh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x5_KHR:a.COMPRESSED_RGBA_ASTC_8x5_KHR;if(n===gh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x6_KHR:a.COMPRESSED_RGBA_ASTC_8x6_KHR;if(n===bh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x8_KHR:a.COMPRESSED_RGBA_ASTC_8x8_KHR;if(n===_h)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x5_KHR:a.COMPRESSED_RGBA_ASTC_10x5_KHR;if(n===vh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x6_KHR:a.COMPRESSED_RGBA_ASTC_10x6_KHR;if(n===xh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x8_KHR:a.COMPRESSED_RGBA_ASTC_10x8_KHR;if(n===yh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x10_KHR:a.COMPRESSED_RGBA_ASTC_10x10_KHR;if(n===Sh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_12x10_KHR:a.COMPRESSED_RGBA_ASTC_12x10_KHR;if(n===Mh)return r===_t?a.COMPRESSED_SRGB8_ALPHA8_ASTC_12x12_KHR:a.COMPRESSED_RGBA_ASTC_12x12_KHR}else return null;if(n===wh||n===Th||n===Eh)if(a=e.get("EXT_texture_compression_bptc"),a!==null){if(n===wh)return r===_t?a.COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT:a.COMPRESSED_RGBA_BPTC_UNORM_EXT;if(n===Th)return a.COMPRESSED_RGB_BPTC_SIGNED_FLOAT_EXT;if(n===Eh)return a.COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT}else return null;if(n===Ah||n===Rh||n===nl||n===Ch)if(a=e.get("EXT_texture_compression_rgtc"),a!==null){if(n===Ah)return a.COMPRESSED_RED_RGTC1_EXT;if(n===Rh)return a.COMPRESSED_SIGNED_RED_RGTC1_EXT;if(n===nl)return a.COMPRESSED_RED_GREEN_RGTC2_EXT;if(n===Ch)return a.COMPRESSED_SIGNED_RED_GREEN_RGTC2_EXT}else return null;return n===Fs?i.UNSIGNED_INT_24_8:i[n]!==void 0?i[n]:null}return{convert:t}}const i2=`
void main() {

	gl_Position = vec4( position, 1.0 );

}`,s2=`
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

}`;class a2{constructor(){this.texture=null,this.mesh=null,this.depthNear=0,this.depthFar=0}init(e,t){if(this.texture===null){const n=new Em(e.texture);(e.depthNear!==t.depthNear||e.depthFar!==t.depthFar)&&(this.depthNear=e.depthNear,this.depthFar=e.depthFar),this.texture=n}}getMesh(e){if(this.texture!==null&&this.mesh===null){const t=e.cameras[0].viewport,n=new It({vertexShader:i2,fragmentShader:s2,uniforms:{depthColor:{value:this.texture},depthWidth:{value:t.z},depthHeight:{value:t.w}}});this.mesh=new it(new Yn(20,20),n)}return this.mesh}reset(){this.texture=null,this.mesh=null}getDepthTexture(){return this.texture}}class r2 extends us{constructor(e,t){super();const n=this;let s=null,a=1,r=null,o="local-floor",l=1,c=null,h=null,d=null,u=null,f=null,g=null;const b=typeof XRWebGLBinding<"u",m=new a2,p={},x=t.getContextAttributes();let y=null,v=null;const S=[],T=[],_=new Ee;let M=null,D=null;const A=new Sn;A.viewport=new Tt;const R=new Sn;R.viewport=new Tt;const L=[A,R],F=new l_;let C=null,k=null;this.cameraAutoUpdate=!0,this.enabled=!1,this.isPresenting=!1,this.getController=function(V){let se=S[V];return se===void 0&&(se=new Kl,S[V]=se),se.getTargetRaySpace()},this.getControllerGrip=function(V){let se=S[V];return se===void 0&&(se=new Kl,S[V]=se),se.getGripSpace()},this.getHand=function(V){let se=S[V];return se===void 0&&(se=new Kl,S[V]=se),se.getHandSpace()};function z(V){const se=T.indexOf(V.inputSource);if(se===-1)return;const me=S[se];me!==void 0&&(me.update(V.inputSource,V.frame,c||r),me.dispatchEvent({type:V.type,data:V.inputSource}))}function H(){s.removeEventListener("select",z),s.removeEventListener("selectstart",z),s.removeEventListener("selectend",z),s.removeEventListener("squeeze",z),s.removeEventListener("squeezestart",z),s.removeEventListener("squeezeend",z),s.removeEventListener("end",H),s.removeEventListener("inputsourceschange",J);for(let V=0;V<S.length;V++){const se=T[V];se!==null&&(T[V]=null,S[V].disconnect(se))}C=null,k=null,m.reset();for(const V in p)delete p[V];if(e.setRenderTarget(y),f=null,u=null,d=null,s=null,v=null,re.stop(),n.isPresenting=!1,e.setPixelRatio(M),e.setSize(_.width,_.height,!1),D!==null){const V=D.camera;V.fov=D.fov,V.zoom=D.zoom,V.updateProjectionMatrix(),D=null}n.dispatchEvent({type:"sessionend"})}this.setFramebufferScaleFactor=function(V){a=V,n.isPresenting===!0&&Ne("WebXRManager: Cannot change framebuffer scale while presenting.")},this.setReferenceSpaceType=function(V){o=V,n.isPresenting===!0&&Ne("WebXRManager: Cannot change reference space type while presenting.")},this.getReferenceSpace=function(){return c||r},this.setReferenceSpace=function(V){c=V},this.getBaseLayer=function(){return u!==null?u:f},this.getBinding=function(){return d===null&&b&&(d=new XRWebGLBinding(s,t)),d},this.getFrame=function(){return g},this.getSession=function(){return s},this.setSession=async function(V){if(s=V,s!==null){if(y=e.getRenderTarget(),s.addEventListener("select",z),s.addEventListener("selectstart",z),s.addEventListener("selectend",z),s.addEventListener("squeeze",z),s.addEventListener("squeezestart",z),s.addEventListener("squeezeend",z),s.addEventListener("end",H),s.addEventListener("inputsourceschange",J),x.xrCompatible!==!0&&await t.makeXRCompatible(),M=e.getPixelRatio(),e.getSize(_),b&&"createProjectionLayer"in XRWebGLBinding.prototype){let me=null,we=null,le=null;x.depth&&(le=x.stencil?t.DEPTH24_STENCIL8:t.DEPTH_COMPONENT24,me=x.stencil?Hi:cs,we=x.stencil?Fs:Si);const _e={colorFormat:t.RGBA8,depthFormat:le,scaleFactor:a};d=this.getBinding(),u=d.createProjectionLayer(_e),s.updateRenderState({layers:[u]}),e.setPixelRatio(1),e.setSize(u.textureWidth,u.textureHeight,!1),v=new _n(u.textureWidth,u.textureHeight,{format:Xn,type:Mn,depthTexture:new ks(u.textureWidth,u.textureHeight,we,void 0,void 0,void 0,void 0,void 0,void 0,me),stencilBuffer:x.stencil,colorSpace:e.outputColorSpace,samples:x.antialias?4:0,resolveDepthBuffer:u.ignoreDepthValues===!1,resolveStencilBuffer:u.ignoreDepthValues===!1,storeMultisampledDepthBuffer:u.ignoreDepthValues===!1,storeMultisampledStencilBuffer:u.ignoreDepthValues===!1})}else{const me={antialias:x.antialias,alpha:!0,depth:x.depth,stencil:x.stencil,framebufferScaleFactor:a};f=new XRWebGLLayer(s,t,me),s.updateRenderState({baseLayer:f}),e.setPixelRatio(1),e.setSize(f.framebufferWidth,f.framebufferHeight,!1),v=new _n(f.framebufferWidth,f.framebufferHeight,{format:Xn,type:Mn,colorSpace:e.outputColorSpace,stencilBuffer:x.stencil,resolveDepthBuffer:f.ignoreDepthValues===!1,resolveStencilBuffer:f.ignoreDepthValues===!1,storeMultisampledDepthBuffer:f.ignoreDepthValues===!1,storeMultisampledStencilBuffer:f.ignoreDepthValues===!1})}v.isXRRenderTarget=!0,this.setFoveation(l),c=null,r=await s.requestReferenceSpace(o),re.setContext(s),re.start(),n.isPresenting=!0,n.dispatchEvent({type:"sessionstart"})}},this.getEnvironmentBlendMode=function(){if(s!==null)return s.environmentBlendMode},this.getDepthTexture=function(){return m.getDepthTexture()};function J(V){for(let se=0;se<V.removed.length;se++){const me=V.removed[se],we=T.indexOf(me);we>=0&&(T[we]=null,S[we].disconnect(me))}for(let se=0;se<V.added.length;se++){const me=V.added[se];let we=T.indexOf(me);if(we===-1){for(let _e=0;_e<S.length;_e++)if(_e>=T.length){T.push(me),we=_e;break}else if(T[_e]===null){T[_e]=me,we=_e;break}if(we===-1)break}const le=S[we];le&&le.connect(me)}}function G(V,se){se===null?V.matrixWorld.copy(V.matrix):V.matrixWorld.multiplyMatrices(se.matrixWorld,V.matrix),V.matrixWorldInverse.copy(V.matrixWorld).invert()}this.updateCamera=function(V){if(s===null)return;let se=V.near,me=V.far;m.texture!==null&&(m.depthNear>0&&(se=m.depthNear),m.depthFar>0&&(me=m.depthFar)),F.near=R.near=A.near=se,F.far=R.far=A.far=me,(C!==F.near||k!==F.far)&&(s.updateRenderState({depthNear:F.near,depthFar:F.far}),C=F.near,k=F.far),F.layers.mask=V.layers.mask|6,A.layers.mask=F.layers.mask&-5,R.layers.mask=F.layers.mask&-3;const we=V.parent,le=F.cameras;G(F,we);for(let _e=0;_e<le.length;_e++)G(le[_e],we);F.projectionMatrix.copy(A.projectionMatrix),F.projectionMatrixInverse.copy(A.projectionMatrixInverse),D===null&&V.isPerspectiveCamera&&(D={camera:V,fov:V.fov,zoom:V.zoom}),j(V,F,we)};function j(V,se,me){me===null?V.matrix.copy(se.matrixWorld):(V.matrix.copy(me.matrixWorld),V.matrix.invert(),V.matrix.multiply(se.matrixWorld)),V.matrix.decompose(V.position,V.quaternion,V.scale),V.updateMatrixWorld(!0),V.projectionMatrix.copy(se.projectionMatrix),V.projectionMatrixInverse.copy(se.projectionMatrixInverse),V.isPerspectiveCamera&&(V.fov=Ta*2*Math.atan(1/V.projectionMatrix.elements[5]),V.zoom=1)}this.getCamera=function(){return F},this.getFoveation=function(){if(!(u===null&&f===null))return l},this.setFoveation=function(V){l=V,u!==null&&(u.fixedFoveation=V),f!==null&&f.fixedFoveation!==void 0&&(f.fixedFoveation=V)},this.hasDepthSensing=function(){return m.texture!==null},this.getDepthSensingMesh=function(){return m.getMesh(F)},this.getCameraTexture=function(V){return p[V]};let ee=null;function he(V,se){if(h=se.getViewerPose(c||r),g=se,h!==null){const me=h.views;f!==null&&(e.setRenderTargetFramebuffer(v,f.framebuffer),e.setRenderTarget(v));let we=!1;me.length!==F.cameras.length&&(F.cameras.length=0,we=!0);for(let ie=0;ie<me.length;ie++){const ae=me[ie];let Fe=null;if(f!==null)Fe=f.getViewport(ae);else{const He=d.getViewSubImage(u,ae);Fe=He.viewport,ie===0&&(e.setRenderTargetTextures(v,He.colorTexture,He.depthStencilTexture),e.setRenderTarget(v))}let De=L[ie];De===void 0&&(De=new Sn,De.layers.enable(ie),De.viewport=new Tt,L[ie]=De),De.matrix.fromArray(ae.transform.matrix),De.matrix.decompose(De.position,De.quaternion,De.scale),De.projectionMatrix.fromArray(ae.projectionMatrix),De.projectionMatrixInverse.copy(De.projectionMatrix).invert(),De.viewport.set(Fe.x,Fe.y,Fe.width,Fe.height),ie===0&&(F.matrix.copy(De.matrix),F.matrix.decompose(F.position,F.quaternion,F.scale)),we===!0&&F.cameras.push(De)}const le=s.enabledFeatures;if(le&&le.includes("depth-sensing")&&s.depthUsage=="gpu-optimized"&&b){d=n.getBinding();const ie=d.getDepthInformation(me[0]);ie&&ie.isValid&&ie.texture&&m.init(ie,s.renderState)}if(le&&le.includes("camera-access")&&b){e.state.unbindTexture(),d=n.getBinding();for(let ie=0;ie<me.length;ie++){const ae=me[ie].camera;if(ae){let Fe=p[ae];Fe||(Fe=new Em,p[ae]=Fe);const De=d.getCameraImage(ae);Fe.sourceTexture=De}}}}for(let me=0;me<S.length;me++){const we=T[me],le=S[me];we!==null&&le!==void 0&&le.update(we,se,c||r)}ee&&ee(V,se),se.detectedPlanes&&n.dispatchEvent({type:"planesdetected",data:se}),g=null}const re=new Im;re.setAnimationLoop(he),this.setAnimationLoop=function(V){ee=V},this.dispose=function(){}}}const o2=new Xe,Vm=new Ye;Vm.set(-1,0,0,0,1,0,0,0,1);function l2(i,e){function t(m,p){m.matrixAutoUpdate===!0&&m.updateMatrix(),p.value.copy(m.matrix)}function n(m,p){p.color.getRGB(m.fogColor.value,Am(i)),p.isFog?(m.fogNear.value=p.near,m.fogFar.value=p.far):p.isFogExp2&&(m.fogDensity.value=p.density)}function s(m,p,x,y,v){p.isNodeMaterial?p.uniformsNeedUpdate=!1:p.isMeshBasicMaterial?a(m,p):p.isMeshLambertMaterial?(a(m,p),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)):p.isMeshToonMaterial?(a(m,p),d(m,p)):p.isMeshPhongMaterial?(a(m,p),h(m,p),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)):p.isMeshStandardMaterial?(a(m,p),u(m,p),p.isMeshPhysicalMaterial&&f(m,p,v)):p.isMeshMatcapMaterial?(a(m,p),g(m,p)):p.isMeshDepthMaterial?a(m,p):p.isMeshDistanceMaterial?(a(m,p),b(m,p)):p.isMeshNormalMaterial?a(m,p):p.isLineBasicMaterial?(r(m,p),p.isLineDashedMaterial&&o(m,p)):p.isPointsMaterial?l(m,p,x,y):p.isSpriteMaterial?c(m,p):p.isShadowMaterial?(m.color.value.copy(p.color),m.opacity.value=p.opacity):p.isShaderMaterial&&(p.uniformsNeedUpdate=!1)}function a(m,p){m.opacity.value=p.opacity,p.color&&m.diffuse.value.copy(p.color),p.emissive&&m.emissive.value.copy(p.emissive).multiplyScalar(p.emissiveIntensity),p.map&&(m.map.value=p.map,t(p.map,m.mapTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.bumpMap&&(m.bumpMap.value=p.bumpMap,t(p.bumpMap,m.bumpMapTransform),m.bumpScale.value=p.bumpScale,p.side===fn&&(m.bumpScale.value*=-1)),p.normalMap&&(m.normalMap.value=p.normalMap,t(p.normalMap,m.normalMapTransform),m.normalScale.value.copy(p.normalScale),p.side===fn&&m.normalScale.value.negate()),p.displacementMap&&(m.displacementMap.value=p.displacementMap,t(p.displacementMap,m.displacementMapTransform),m.displacementScale.value=p.displacementScale,m.displacementBias.value=p.displacementBias),p.emissiveMap&&(m.emissiveMap.value=p.emissiveMap,t(p.emissiveMap,m.emissiveMapTransform)),p.specularMap&&(m.specularMap.value=p.specularMap,t(p.specularMap,m.specularMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest);const x=e.get(p),y=x.envMap,v=x.envMapRotation;y&&(m.envMap.value=y,m.envMapRotation.value.setFromMatrix4(o2.makeRotationFromEuler(v)).transpose(),y.isCubeTexture&&y.isRenderTargetTexture===!1&&m.envMapRotation.value.premultiply(Vm),m.reflectivity.value=p.reflectivity,m.ior.value=p.ior,m.refractionRatio.value=p.refractionRatio),p.lightMap&&(m.lightMap.value=p.lightMap,m.lightMapIntensity.value=p.lightMapIntensity,t(p.lightMap,m.lightMapTransform)),p.aoMap&&(m.aoMap.value=p.aoMap,m.aoMapIntensity.value=p.aoMapIntensity,t(p.aoMap,m.aoMapTransform))}function r(m,p){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,p.map&&(m.map.value=p.map,t(p.map,m.mapTransform))}function o(m,p){m.dashSize.value=p.dashSize,m.totalSize.value=p.dashSize+p.gapSize,m.scale.value=p.scale}function l(m,p,x,y){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,m.size.value=p.size*x,m.scale.value=y*.5,p.map&&(m.map.value=p.map,t(p.map,m.uvTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest)}function c(m,p){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,m.rotation.value=p.rotation,p.map&&(m.map.value=p.map,t(p.map,m.mapTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest)}function h(m,p){m.specular.value.copy(p.specular),m.shininess.value=Math.max(p.shininess,1e-4)}function d(m,p){p.gradientMap&&(m.gradientMap.value=p.gradientMap)}function u(m,p){m.metalness.value=p.metalness,p.metalnessMap&&(m.metalnessMap.value=p.metalnessMap,t(p.metalnessMap,m.metalnessMapTransform)),m.roughness.value=p.roughness,p.roughnessMap&&(m.roughnessMap.value=p.roughnessMap,t(p.roughnessMap,m.roughnessMapTransform)),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)}function f(m,p,x){m.ior.value=p.ior,p.diffuseRoughness>0&&(m.diffuseRoughness.value=p.diffuseRoughness,p.diffuseRoughnessMap&&(m.diffuseRoughnessMap.value=p.diffuseRoughnessMap,t(p.diffuseRoughnessMap,m.diffuseRoughnessMapTransform))),p.sheen>0&&(m.sheenColor.value.copy(p.sheenColor).multiplyScalar(p.sheen),m.sheenRoughness.value=p.sheenRoughness,p.sheenColorMap&&(m.sheenColorMap.value=p.sheenColorMap,t(p.sheenColorMap,m.sheenColorMapTransform)),p.sheenRoughnessMap&&(m.sheenRoughnessMap.value=p.sheenRoughnessMap,t(p.sheenRoughnessMap,m.sheenRoughnessMapTransform))),p.clearcoat>0&&(m.clearcoat.value=p.clearcoat,m.clearcoatRoughness.value=p.clearcoatRoughness,p.clearcoatMap&&(m.clearcoatMap.value=p.clearcoatMap,t(p.clearcoatMap,m.clearcoatMapTransform)),p.clearcoatRoughnessMap&&(m.clearcoatRoughnessMap.value=p.clearcoatRoughnessMap,t(p.clearcoatRoughnessMap,m.clearcoatRoughnessMapTransform)),p.clearcoatNormalMap&&(m.clearcoatNormalMap.value=p.clearcoatNormalMap,t(p.clearcoatNormalMap,m.clearcoatNormalMapTransform),m.clearcoatNormalScale.value.copy(p.clearcoatNormalScale),p.side===fn&&m.clearcoatNormalScale.value.negate())),p.dispersion>0&&(m.dispersion.value=p.dispersion),p.retroreflectivity>0&&(m.retroreflectivity.value=p.retroreflectivity),p.iridescence>0&&(m.iridescence.value=p.iridescence,m.iridescenceIOR.value=p.iridescenceIOR,m.iridescenceThicknessMinimum.value=p.iridescenceThicknessMinimum,m.iridescenceThicknessMaximum.value=p.iridescenceThicknessMaximum,p.iridescenceMap&&(m.iridescenceMap.value=p.iridescenceMap,t(p.iridescenceMap,m.iridescenceMapTransform)),p.iridescenceThicknessMap&&(m.iridescenceThicknessMap.value=p.iridescenceThicknessMap,t(p.iridescenceThicknessMap,m.iridescenceThicknessMapTransform))),p.transmission>0&&(m.transmission.value=p.transmission,m.transmissionSamplerMap.value=x.texture,m.transmissionSamplerSize.value.set(x.width,x.height),p.transmissionMap&&(m.transmissionMap.value=p.transmissionMap,t(p.transmissionMap,m.transmissionMapTransform)),m.thickness.value=p.thickness,p.thicknessMap&&(m.thicknessMap.value=p.thicknessMap,t(p.thicknessMap,m.thicknessMapTransform)),m.attenuationDistance.value=p.attenuationDistance,m.attenuationColor.value.copy(p.attenuationColor)),p.anisotropy>0&&(m.anisotropyVector.value.set(p.anisotropy*Math.cos(p.anisotropyRotation),p.anisotropy*Math.sin(p.anisotropyRotation)),p.anisotropyMap&&(m.anisotropyMap.value=p.anisotropyMap,t(p.anisotropyMap,m.anisotropyMapTransform))),m.specularIntensity.value=p.specularIntensity,m.specularColor.value.copy(p.specularColor),p.specularColorMap&&(m.specularColorMap.value=p.specularColorMap,t(p.specularColorMap,m.specularColorMapTransform)),p.specularIntensityMap&&(m.specularIntensityMap.value=p.specularIntensityMap,t(p.specularIntensityMap,m.specularIntensityMapTransform))}function g(m,p){p.matcap&&(m.matcap.value=p.matcap)}function b(m,p){const x=e.get(p).light;m.referencePosition.value.setFromMatrixPosition(x.matrixWorld),m.nearDistance.value=x.shadow.camera.near,m.farDistance.value=x.shadow.camera.far}return{refreshFogUniforms:n,refreshMaterialUniforms:s}}function c2(i,e,t,n){let s={},a={};function r(x,y){const v=y.program;n.uniformBlockBinding(x,v,s[x.id])}function o(x,y){let v=s[x.id];v===void 0&&(g(x),v=l(x),s[x.id]=v,x.addEventListener("dispose",m));const S=y.program;n.updateUBOMapping(x,S);const T=e.render.frame;a[x.id]!==T&&(c(x),a[x.id]=T)}function l(x){const y=i.createBuffer(),v=x.__size,S=x.usage;return i.bindBuffer(i.UNIFORM_BUFFER,y),i.bufferData(i.UNIFORM_BUFFER,v,S),i.bindBuffer(i.UNIFORM_BUFFER,null),y}function c(x){const y=s[x.id],v=x.uniforms,S=x.__cache;i.bindBuffer(i.UNIFORM_BUFFER,y);for(let T=0,_=v.length;T<_;T++){const M=v[T];if(Array.isArray(M))for(let D=0,A=M.length;D<A;D++)h(M[D],T,D,S);else h(M,T,0,S)}i.bindBuffer(i.UNIFORM_BUFFER,null)}function h(x,y,v,S){if(u(x,y,v,S)===!0){const T=x.__offset,_=x.value;if(Array.isArray(_)){let M=0;for(let D=0;D<_.length;D++){const A=_[D],R=b(A,!0);d(A,x.__data,M),M+=R.storage/Float32Array.BYTES_PER_ELEMENT}}else d(_,x.__data,0);i.bufferSubData(i.UNIFORM_BUFFER,T,x.__data)}}function d(x,y,v){typeof x=="number"||typeof x=="boolean"?y[v]=x:x.isMatrix3?(y[v]=x.elements[0],y[v+1]=x.elements[1],y[v+2]=x.elements[2],y[v+3]=0,y[v+4]=x.elements[3],y[v+5]=x.elements[4],y[v+6]=x.elements[5],y[v+7]=0,y[v+8]=x.elements[6],y[v+9]=x.elements[7],y[v+10]=x.elements[8],y[v+11]=0):ArrayBuffer.isView(x)?y.set(x.subarray(0,y.length-v),v):x.toArray(y,v)}function u(x,y,v,S){const T=x.value,_=y+"_"+v;if(Array.isArray(T)){S[_]===void 0&&(S[_]=[]);const M=S[_];let D=!1;for(let A=0;A<T.length;A++)f(T[A],M,A)===!0&&(D=!0);return D}return f(T,S,_)}function f(x,y,v){if(y[v]===void 0)return typeof x=="number"||typeof x=="boolean"?y[v]=x:ArrayBuffer.isView(x)?y[v]=x.slice():y[v]=x.clone(),!0;{const S=y[v];if(typeof x=="number"||typeof x=="boolean"){if(S!==x)return y[v]=x,!0}else{if(ArrayBuffer.isView(x))return!0;if(S.equals(x)===!1)return S.copy(x),!0}}return!1}function g(x){const y=x.uniforms;let v=0;const S=16;for(let _=0,M=y.length;_<M;_++){const D=Array.isArray(y[_])?y[_]:[y[_]];for(let A=0,R=D.length;A<R;A++){const L=D[A],F=Array.isArray(L.value)?L.value:[L.value],C=Array.isArray(y[_])||Array.isArray(L.value);let k=v;for(let H=0,J=F.length;H<J;H++){const G=F[H],j=b(G,C),ee=v%S,he=ee%j.boundary,re=ee+he;v+=he,re!==0&&S-re<j.storage&&(v+=S-re),H===0&&(k=v),v+=j.storage}const z=L.type==="int"?Int32Array:L.type==="uint"?Uint32Array:Float32Array;L.__data=new z((v-k)/Float32Array.BYTES_PER_ELEMENT),L.__offset=k}}const T=v%S;return T>0&&(v+=S-T),x.__size=v,x.__cache={},this}function b(x,y){const v={boundary:0,storage:0};return typeof x=="number"||typeof x=="boolean"?(v.boundary=4,v.storage=4):x.isVector2?(v.boundary=8,v.storage=8):x.isVector3||x.isColor?(v.boundary=16,v.storage=12):x.isVector4?(v.boundary=16,v.storage=16):x.isMatrix3?(v.boundary=16,v.storage=48):x.isMatrix4?(v.boundary=16,v.storage=64):x.isTexture?Ne("WebGLRenderer: Texture samplers can not be part of an uniforms group."):ArrayBuffer.isView(x)?(v.boundary=16,v.storage=x.byteLength):Ne("WebGLRenderer: Unsupported uniform value type.",x),y===!0&&(v.boundary=16,v.storage=Math.ceil(v.storage/16)*16),v}function m(x){const y=x.target;y.removeEventListener("dispose",m),i.deleteBuffer(s[y.id]),delete s[y.id],delete a[y.id]}function p(){for(const x in s)i.deleteBuffer(s[x]);s={},a={}}return{bind:r,update:o,dispose:p}}const h2=new Uint16Array([12469,15057,12620,14925,13266,14620,13807,14376,14323,13990,14545,13625,14713,13328,14840,12882,14931,12528,14996,12233,15039,11829,15066,11525,15080,11295,15085,10976,15082,10705,15073,10495,13880,14564,13898,14542,13977,14430,14158,14124,14393,13732,14556,13410,14702,12996,14814,12596,14891,12291,14937,11834,14957,11489,14958,11194,14943,10803,14921,10506,14893,10278,14858,9960,14484,14039,14487,14025,14499,13941,14524,13740,14574,13468,14654,13106,14743,12678,14818,12344,14867,11893,14889,11509,14893,11180,14881,10751,14852,10428,14812,10128,14765,9754,14712,9466,14764,13480,14764,13475,14766,13440,14766,13347,14769,13070,14786,12713,14816,12387,14844,11957,14860,11549,14868,11215,14855,10751,14825,10403,14782,10044,14729,9651,14666,9352,14599,9029,14967,12835,14966,12831,14963,12804,14954,12723,14936,12564,14917,12347,14900,11958,14886,11569,14878,11247,14859,10765,14828,10401,14784,10011,14727,9600,14660,9289,14586,8893,14508,8533,15111,12234,15110,12234,15104,12216,15092,12156,15067,12010,15028,11776,14981,11500,14942,11205,14902,10752,14861,10393,14812,9991,14752,9570,14682,9252,14603,8808,14519,8445,14431,8145,15209,11449,15208,11451,15202,11451,15190,11438,15163,11384,15117,11274,15055,10979,14994,10648,14932,10343,14871,9936,14803,9532,14729,9218,14645,8742,14556,8381,14461,8020,14365,7603,15273,10603,15272,10607,15267,10619,15256,10631,15231,10614,15182,10535,15118,10389,15042,10167,14963,9787,14883,9447,14800,9115,14710,8665,14615,8318,14514,7911,14411,7507,14279,7198,15314,9675,15313,9683,15309,9712,15298,9759,15277,9797,15229,9773,15166,9668,15084,9487,14995,9274,14898,8910,14800,8539,14697,8234,14590,7790,14479,7409,14367,7067,14178,6621,15337,8619,15337,8631,15333,8677,15325,8769,15305,8871,15264,8940,15202,8909,15119,8775,15022,8565,14916,8328,14804,8009,14688,7614,14569,7287,14448,6888,14321,6483,14088,6171,15350,7402,15350,7419,15347,7480,15340,7613,15322,7804,15287,7973,15229,8057,15148,8012,15046,7846,14933,7611,14810,7357,14682,7069,14552,6656,14421,6316,14251,5948,14007,5528,15356,5942,15356,5977,15353,6119,15348,6294,15332,6551,15302,6824,15249,7044,15171,7122,15070,7050,14949,6861,14818,6611,14679,6349,14538,6067,14398,5651,14189,5311,13935,4958,15359,4123,15359,4153,15356,4296,15353,4646,15338,5160,15311,5508,15263,5829,15188,6042,15088,6094,14966,6001,14826,5796,14678,5543,14527,5287,14377,4985,14133,4586,13869,4257,15360,1563,15360,1642,15358,2076,15354,2636,15341,3350,15317,4019,15273,4429,15203,4732,15105,4911,14981,4932,14836,4818,14679,4621,14517,4386,14359,4156,14083,3795,13808,3437,15360,122,15360,137,15358,285,15355,636,15344,1274,15322,2177,15281,2765,15215,3223,15120,3451,14995,3569,14846,3567,14681,3466,14511,3305,14344,3121,14037,2800,13753,2467,15360,0,15360,1,15359,21,15355,89,15346,253,15325,479,15287,796,15225,1148,15133,1492,15008,1749,14856,1882,14685,1886,14506,1783,14324,1608,13996,1398,13702,1183]);let hi=null;function d2(){return hi===null&&(hi=new Os(h2,16,16,Us,jt),hi.name="DFG_LUT",hi.minFilter=Nt,hi.magFilter=Nt,hi.wrapS=Un,hi.wrapT=Un,hi.generateMipmaps=!1,hi.needsUpdate=!0),hi}class u2{constructor(e={}){const{canvas:t=O1(),context:n=null,depth:s=!0,stencil:a=!1,alpha:r=!1,antialias:o=!1,premultipliedAlpha:l=!0,preserveDrawingBuffer:c=!1,powerPreference:h="default",failIfMajorPerformanceCaveat:d=!1,reversedDepthBuffer:u=!1,outputBufferType:f=Mn}=e;this.isWebGLRenderer=!0;let g;if(n!==null){if(typeof WebGLRenderingContext<"u"&&n instanceof WebGLRenderingContext)throw new Error("THREE.WebGLRenderer: WebGL 1 is not supported since r163.");g=n.getContextAttributes().alpha}else g=r;const b=f,m=new Set([ud,dd,hd]),p=new Set([Mn,Si,Tr,Fs,od,ld]),x=new Uint32Array(4),y=new Int32Array(4),v={textures:[],min:[],max:[],resolution:[]};let S=null,T=null;const _=[],M=[];let D=null;this.domElement=t,this.debug={checkShaderErrors:!0,diagnostics:{keywords:!1},onShaderError:null},this.autoClear=!0,this.autoClearColor=!0,this.autoClearDepth=!0,this.autoClearStencil=!0,this.sortObjects=!0,this.clippingPlanes=[],this.localClippingEnabled=!1,this.toneMapping=qi,this.toneMappingExposure=1,this.transmissionResolutionScale=1;const A=this;let R=!1,L=null,F=null,C=null,k=null;this._outputColorSpace=Lt;let z=0,H=0,J=null,G=-1,j=null;const ee=new Tt,he=new Tt;let re=null;const V=new Ie(0);let se=0,me=t.width,we=t.height,le=1,_e=null,ne=null;const ie=new Tt(0,0,me,we),ae=new Tt(0,0,me,we);let Fe=!1;const De=new Lr,He=new yd;let Ve=!1,lt=!1;const je=new Xe,an=new N,Et=new Tt,Gt={background:null,fog:null,environment:null,overrideMaterial:null,isScene:!0};let Ht=!1;function Vt(){return J===null?le:1}let B=n;function Mt(E,U){return t.getContext(E,U)}let ht,ft,ge,At,Ue,Ge,P,w,W,oe,te,de,pe,$,Z,ue,I,Q,Y,ve,fe,be,Oe;try{const E={alpha:!0,depth:s,stencil:a,antialias:o,premultipliedAlpha:l,preserveDrawingBuffer:c,powerPreference:h,failIfMajorPerformanceCaveat:d};if("setAttribute"in t&&t.setAttribute("data-engine",`three.js r${sd}`),t.addEventListener("webglcontextlost",ze,!1),t.addEventListener("webglcontextrestored",Je,!1),t.addEventListener("webglcontextcreationerror",Se,!1),B===null){const U="webgl2";if(B=Mt(U,E),B===null)throw Mt(U)?new Error("THREE.WebGLRenderer: Error creating WebGL context with your selected attributes."):new Error("THREE.WebGLRenderer: Error creating WebGL context.")}Ze()}catch(E){throw t.removeEventListener("webglcontextlost",ze,!1),t.removeEventListener("webglcontextrestored",Je,!1),t.removeEventListener("webglcontextcreationerror",Se,!1),We("WebGLRenderer: "+E.message),E}function Ze(){ht=new my(B),ht.init(),fe=new n2(B,ht),ft=new sy(B,ht,e,fe),ge=new e2(B,ht),ft.reversedDepthBuffer&&u&&ge.buffers.depth.setReversed(!0),F=B.createFramebuffer(),C=B.createFramebuffer(),k=B.createFramebuffer(),At=new _y(B),Ue=new zS,Ge=new t2(B,ht,ge,Ue,ft,fe,At),P=new py(A),w=new x_(B),be=new ny(B,w),W=new gy(B,w,At,be),oe=new xy(B,W,w,be,At),Q=new vy(B,ft,Ge),Z=new ay(Ue),te=new BS(A,P,ht,ft,be,Z),de=new l2(A,Ue),pe=new HS,$=new KS(ht),I=new ty(A,P,ge,oe,g,l),ue=new QS(A,oe,ft),Oe=new c2(B,At,ft,ge),Y=new iy(B,ht,At),ve=new by(B,ht,At),At.programs=te.programs,A.capabilities=ft,A.extensions=ht,A.properties=Ue,A.renderLists=pe,A.shadowMap=ue,A.state=ge,A.info=At}b!==Mn&&(D=new Sy(b,t.width,t.height,o,s,a));const ce=new r2(A,B);this.xr=ce,this.getContext=function(){return B},this.getContextAttributes=function(){return B.getContextAttributes()},this.forceContextLoss=function(){const E=ht.get("WEBGL_lose_context");E&&E.loseContext()},this.forceContextRestore=function(){const E=ht.get("WEBGL_lose_context");E&&E.restoreContext()},this.getPixelRatio=function(){return le},this.setPixelRatio=function(E){E!==void 0&&(le=E,this.setSize(me,we,!1))},this.getSize=function(E){return E.set(me,we)},this.setSize=function(E,U,K=!0){if(ce.isPresenting){Ne("WebGLRenderer: Can't change size while VR device is presenting.");return}me=E,we=U,t.width=Math.floor(E*le),t.height=Math.floor(U*le),K===!0&&(t.style.width=E+"px",t.style.height=U+"px"),D!==null&&D.setSize(t.width,t.height),this.setViewport(0,0,E,U)},this.getDrawingBufferSize=function(E){return E.set(me*le,we*le).floor()},this.setDrawingBufferSize=function(E,U,K){me=E,we=U,le=K,t.width=Math.floor(E*K),t.height=Math.floor(U*K),this.setViewport(0,0,E,U)},this.setEffects=function(E){if(b===Mn){We("WebGLRenderer: setEffects() requires outputBufferType set to HalfFloatType or FloatType.");return}if(E){for(let U=0;U<E.length;U++)if(E[U].isOutputPass===!0){Ne("WebGLRenderer: OutputPass is not needed in setEffects(). Tone mapping and color space conversion are applied automatically.");break}}D.setEffects(E||[])},this.getCurrentViewport=function(E){return E.copy(ee)},this.getViewport=function(E){return E.copy(ie)},this.setViewport=function(E,U,K,q){E.isVector4?ie.set(E.x,E.y,E.z,E.w):ie.set(E,U,K,q),ge.viewport(ee.copy(ie).multiplyScalar(Vt()).round())},this.getScissor=function(E){return E.copy(ae)},this.setScissor=function(E,U,K,q){E.isVector4?ae.set(E.x,E.y,E.z,E.w):ae.set(E,U,K,q),ge.scissor(he.copy(ae).multiplyScalar(Vt()).round())},this.getScissorTest=function(){return Fe},this.setScissorTest=function(E){ge.setScissorTest(Fe=E)},this.setOpaqueSort=function(E){_e=E},this.setTransparentSort=function(E){ne=E},this.getClearColor=function(E){return E.copy(I.getClearColor())},this.setClearColor=function(){I.setClearColor(...arguments)},this.getClearAlpha=function(){return I.getClearAlpha()},this.setClearAlpha=function(){I.setClearAlpha(...arguments)},this.clear=function(E=!0,U=!0,K=!0){let q=0;if(E){let X=!1;if(J!==null){const ye=J.texture.format;X=m.has(ye)}if(X){const ye=J.texture.type,Re=p.has(ye),xe=I.getClearColor(),Te=I.getClearAlpha(),Le=xe.r,Ke=xe.g,at=xe.b;Re?(x[0]=Le,x[1]=Ke,x[2]=at,x[3]=Te,B.clearBufferuiv(B.COLOR,0,x)):(y[0]=Le,y[1]=Ke,y[2]=at,y[3]=Te,B.clearBufferiv(B.COLOR,0,y))}else q|=B.COLOR_BUFFER_BIT}U&&(q|=B.DEPTH_BUFFER_BIT,this.state.buffers.depth.setMask(!0)),K&&(q|=B.STENCIL_BUFFER_BIT,this.state.buffers.stencil.setMask(4294967295)),q!==0&&B.clear(q)},this.clearColor=function(){this.clear(!0,!1,!1)},this.clearDepth=function(){this.clear(!1,!0,!1)},this.clearStencil=function(){this.clear(!1,!1,!0)},this.setNodesHandler=function(E){E.setRenderer(this),L=E},this.dispose=function(){t.removeEventListener("webglcontextlost",ze,!1),t.removeEventListener("webglcontextrestored",Je,!1),t.removeEventListener("webglcontextcreationerror",Se,!1),I.dispose(),pe.dispose(),$.dispose(),Ge.dispose(),Ue.dispose(),P.dispose(),oe.dispose(),W.dispose(),be.dispose(),Oe.dispose(),te.dispose(),ce.dispose(),ce.removeEventListener("sessionstart",$d),ce.removeEventListener("sessionend",Yd),fs.stop()};function ze(E){E.preventDefault(),al("WebGLRenderer: Context Lost."),R=!0}function Je(){al("WebGLRenderer: Context Restored."),R=!1;const E=At.autoReset,U=ue.enabled,K=ue.autoUpdate,q=ue.needsUpdate,X=ue.type;Ze(),At.autoReset=E,ue.enabled=U,ue.autoUpdate=K,ue.needsUpdate=q,ue.type=X}function Se(E){We("WebGLRenderer: A WebGL context could not be created. Reason: ",E.statusMessage)}function bt(E){const U=E.target;U.removeEventListener("dispose",bt),Jt(U)}function Jt(E){ji(E),Ue.remove(E)}function ji(E){const U=Ue.get(E).programs;U!==void 0&&(U.forEach(function(K){te.releaseProgram(K)}),E.isShaderMaterial&&te.releaseShaderCache(E))}this.renderBufferDirect=function(E,U,K,q,X,ye){U===null&&(U=Gt);const Re=X.isMesh&&X.matrixWorld.determinantAffine()<0,xe=I0(E,U,K,q,X);ge.setMaterial(q,Re);let Te=K.index,Le=1;if(q.wireframe===!0){if(Te=W.getWireframeAttribute(K),Te===void 0)return;Le=2}const Ke=K.drawRange,at=K.attributes.position;let Ce=Ke.start*Le,rt=(Ke.start+Ke.count)*Le;ye!==null&&(Ce=Math.max(Ce,ye.start*Le),rt=Math.min(rt,(ye.start+ye.count)*Le)),Te!==null?(Ce=Math.max(Ce,0),rt=Math.min(rt,Te.count)):at!=null&&(Ce=Math.max(Ce,0),rt=Math.min(rt,at.count));const Ut=rt-Ce;if(Ut<0||Ut===1/0)return;be.setup(X,q,xe,K,Te);let wt,yt=Y;if(Te!==null&&(wt=w.get(Te),yt=ve,yt.setIndex(wt)),X.isMesh)q.wireframe===!0?(ge.setLineWidth(q.wireframeLinewidth*Vt()),yt.setMode(B.LINES)):yt.setMode(B.TRIANGLES);else if(X.isLine){let ln=q.linewidth;ln===void 0&&(ln=1),ge.setLineWidth(ln*Vt()),X.isLineSegments?yt.setMode(B.LINES):X.isLineLoop?yt.setMode(B.LINE_LOOP):yt.setMode(B.LINE_STRIP)}else X.isPoints?yt.setMode(B.POINTS):X.isSprite&&yt.setMode(B.TRIANGLES);if(X.isBatchedMesh)if(ht.get("WEBGL_multi_draw"))yt.renderMultiDraw(X._multiDrawStarts,X._multiDrawCounts,X._multiDrawCount);else{const ln=X._multiDrawStarts,Pe=X._multiDrawCounts,pn=X._multiDrawCount,pt=Te?w.get(Te).bytesPerElement:1,ps=Ue.get(q).currentProgram.getUniforms();for(let cn=0;cn<pn;cn++)ps.setValue(B,"_gl_DrawID",cn),yt.render(ln[cn]/pt,Pe[cn])}else if(X.isInstancedMesh)yt.renderInstances(Ce,Ut,X.count);else if(K.isInstancedBufferGeometry){const ln=K._maxInstanceCount!==void 0?K._maxInstanceCount:1/0,Pe=Math.min(K.instanceCount,ln);yt.renderInstances(Ce,Ut,Pe)}else yt.render(Ce,Ut)};function Kd(E,U,K,q){L!==null&&E.isNodeMaterial&&L.setObject(q,E),Ve===!0&&Z.setState(E,K,!1),E.transparent===!0&&E.side===Nn&&E.forceSinglePass===!1?(E.side=fn,E.needsUpdate=!0,Ua(E,U,q),E.side=ls,E.needsUpdate=!0,Ua(E,U,q),E.side=Nn):Ua(E,U,q)}this.compile=function(E,U,K=null){K===null&&(K=E),L!==null&&L.renderStart(E,U,K),T=$.get(K),T.init(U),M.push(T),K.traverseVisible(function(X){X.isLight&&X.layers.test(U.layers)&&(T.pushLight(X),X.castShadow&&T.pushShadow(X))}),E!==K&&E.traverseVisible(function(X){X.isLight&&X.layers.test(U.layers)&&(T.pushLight(X),X.castShadow&&T.pushShadow(X))}),T.setupLights(),L!==null&&L.updateLights(T.state.lightsArray),lt=this.localClippingEnabled,Ve=Z.init(this.clippingPlanes,lt),Ve===!0&&Z.setGlobalState(this.clippingPlanes,U),L!==null&&ue.render(T.state.shadowsArray,K,U);const q=new Set;return E.traverse(function(X){if(!(X.isMesh||X.isPoints||X.isLine||X.isSprite))return;const ye=X.material;if(ye)if(Array.isArray(ye))for(let Re=0;Re<ye.length;Re++){const xe=ye[Re];Kd(xe,K,U,X),q.add(xe)}else Kd(ye,K,U,X),q.add(ye)}),T=M.pop(),L!==null&&L.renderEnd(),q},this.compileAsync=function(E,U,K=null){const q=this.compile(E,U,K);return new Promise(X=>{function ye(){if(q.forEach(function(Re){const Te=Ue.get(Re).currentProgram;(Te===void 0||Te.isReady())&&q.delete(Re)}),q.size===0){X(E);return}setTimeout(ye,10)}ht.get("KHR_parallel_shader_compile")!==null?ye():setTimeout(ye,10)})};let Il=null;function D0(E){Il&&Il(E)}function $d(){fs.stop()}function Yd(){fs.start()}const fs=new Im;fs.setAnimationLoop(D0),typeof self<"u"&&fs.setContext(self),this.setAnimationLoop=function(E){Il=E,ce.setAnimationLoop(E),E===null?fs.stop():fs.start()},ce.addEventListener("sessionstart",$d),ce.addEventListener("sessionend",Yd),this.render=function(E,U){if(U!==void 0&&U.isCamera!==!0){We("WebGLRenderer.render: camera is not an instance of THREE.Camera.");return}if(R===!0)return;L!==null&&L.renderStart(E,U);const K=ce.enabled===!0&&ce.isPresenting===!0,q=D!==null&&(J===null||K)&&D.begin(A,J);if(E.matrixWorldAutoUpdate===!0&&E.updateMatrixWorld(),U.parent===null&&U.matrixWorldAutoUpdate===!0&&U.updateMatrixWorld(),ce.enabled===!0&&ce.isPresenting===!0&&(D===null||D.isCompositing()===!1)&&(ce.cameraAutoUpdate===!0&&ce.updateCamera(U),U=ce.getCamera()),E.isScene===!0&&E.onBeforeRender(A,E,U,J),T=$.get(E,M.length),T.init(U),T.state.textureUnits=Ge.getTextureUnits(),M.push(T),je.multiplyMatrices(U.projectionMatrix,U.matrixWorldInverse),U.isArrayCamera?He.setFromArrayCamera(U):De.setFromProjectionMatrix(je,ai,U.reversedDepth),lt=this.localClippingEnabled,Ve=Z.init(this.clippingPlanes,lt),S=pe.get(E,_.length),S.init(),_.push(S),this.info.render.frame++,ce.enabled===!0&&ce.isPresenting===!0){const Re=A.xr.getDepthSensingMesh();Re!==null&&Nl(Re,U,-1/0,A.sortObjects)}Nl(E,U,0,A.sortObjects),S.finish(),L!==null&&L.updateLights(T.state.lightsArray),A.sortObjects===!0&&S.sort(_e,ne),Ht=ce.enabled===!1||ce.isPresenting===!1||ce.hasDepthSensing()===!1,Ht&&I.addToRenderList(S,E),this.info.autoReset===!0&&this.info.reset(),Ve===!0&&Z.beginShadows();const X=T.state.shadowsArray;if(ue.render(X,E,U),Ve===!0&&Z.endShadows(),(q&&D.hasRenderPass())===!1){const Re=S.opaque,xe=S.transmissive;if(T.setupLights(),U.isArrayCamera){const Te=U.cameras;if(xe.length>0)for(let Le=0,Ke=Te.length;Le<Ke;Le++){const at=Te[Le];Zd(Re,xe,E,at)}Ht&&I.render(E);for(let Le=0,Ke=Te.length;Le<Ke;Le++){const at=Te[Le];Jd(S,E,at,at.viewport)}}else xe.length>0&&Zd(Re,xe,E,U),Ht&&I.render(E),Jd(S,E,U)}J!==null&&H===0&&(Ge.updateMultisampleRenderTarget(J),Ge.updateRenderTargetMipmap(J)),q&&D.end(A),E.isScene===!0&&E.onAfterRender(A,E,U),be.resetDefaultState(),G=-1,j=null,M.pop(),M.length>0?(T=M[M.length-1],Ge.setTextureUnits(T.state.textureUnits),Ve===!0&&Z.setGlobalState(A.clippingPlanes,T.state.camera)):T=null,_.pop(),_.length>0?S=_[_.length-1]:S=null,L!==null&&L.renderEnd()};function Nl(E,U,K,q){if(E.visible===!1)return;if(E.layers.test(U.layers)){if(E.isGroup)K=E.renderOrder;else if(E.isLOD)E.autoUpdate===!0&&E.update(U);else if(E.isLight)T.pushLight(E),E.castShadow&&T.pushShadow(E);else if(E.isSprite){const Re=U.isArrayCamera?He:De;if(!E.frustumCulled||E.intersectsFrustum(Re)){q&&Et.setFromMatrixPosition(E.matrixWorld).applyMatrix4(je);const xe=oe.update(E),Te=E.material;Te.visible&&S.push(E,xe,Te,K,Et.z,null,U)}}else if(E.isMesh||E.isLine||E.isPoints){const Re=U.isArrayCamera?He:De;if(!E.frustumCulled||E.intersectsFrustum(Re)){const xe=oe.update(E),Te=E.material;if(q&&(E.boundingSphere!==void 0?(E.boundingSphere===null&&E.computeBoundingSphere(),Et.copy(E.boundingSphere.center)):(xe.boundingSphere===null&&xe.computeBoundingSphere(),Et.copy(xe.boundingSphere.center)),Et.applyMatrix4(E.matrixWorld).applyMatrix4(je)),Array.isArray(Te)){const Le=xe.groups;for(let Ke=0,at=Le.length;Ke<at;Ke++){const Ce=Le[Ke],rt=Te[Ce.materialIndex];rt&&rt.visible&&S.push(E,xe,rt,K,Et.z,Ce,U)}}else Te.visible&&S.push(E,xe,Te,K,Et.z,null,U)}}}const ye=E.children;for(let Re=0,xe=ye.length;Re<xe;Re++)Nl(ye[Re],U,K,q)}function Jd(E,U,K,q){const{opaque:X,transmissive:ye,transparent:Re}=E;T.setupLightsView(K),Ve===!0&&Z.setGlobalState(A.clippingPlanes,K),q&&ge.viewport(ee.copy(q)),X.length>0&&Wr(X,U,K),ye.length>0&&Wr(ye,U,K),Re.length>0&&Wr(Re,U,K),ge.buffers.depth.setTest(!0),ge.buffers.depth.setMask(!0),ge.buffers.color.setMask(!0),ge.setPolygonOffset(!1)}function Zd(E,U,K,q){if((K.isScene===!0?K.overrideMaterial:null)!==null)return;if(T.state.transmissionRenderTarget[q.id]===void 0){const Ce=ht.has("EXT_color_buffer_half_float")||ht.has("EXT_color_buffer_float");T.state.transmissionRenderTarget[q.id]=new _n(1,1,{generateMipmaps:!0,type:Ce?jt:Mn,minFilter:si,samples:Math.max(4,ft.samples),stencilBuffer:a,resolveDepthBuffer:!1,resolveStencilBuffer:!1,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,colorSpace:st.workingColorSpace})}const ye=T.state.transmissionRenderTarget[q.id],Re=q.viewport||ee;ye.setSize(Re.z*A.transmissionResolutionScale,Re.w*A.transmissionResolutionScale);const xe=A.getRenderTarget(),Te=A.getActiveCubeFace(),Le=A.getActiveMipmapLevel();A.setRenderTarget(ye),A.getClearColor(V),se=A.getClearAlpha(),se<1&&A.setClearColor(16777215,.5),A.clear(),Ht&&I.render(K);const Ke=A.toneMapping;A.toneMapping=qi;const at=q.viewport;if(q.viewport!==void 0&&(q.viewport=void 0),T.setupLightsView(q),Ve===!0&&Z.setGlobalState(A.clippingPlanes,q),Wr(E,K,q),Ge.updateMultisampleRenderTarget(ye),Ge.updateRenderTargetMipmap(ye),ht.has("WEBGL_multisampled_render_to_texture")===!1){let Ce=!1;for(let rt=0,Ut=U.length;rt<Ut;rt++){const wt=U[rt],{object:yt,geometry:ln,material:Pe,group:pn}=wt;if(Pe.side===Nn&&yt.layers.test(q.layers)){const pt=Pe.side;Pe.side=fn,Pe.needsUpdate=!0,Qd(yt,K,q,ln,Pe,pn),Pe.side=pt,Pe.needsUpdate=!0,Ce=!0}}Ce===!0&&(Ge.updateMultisampleRenderTarget(ye),Ge.updateRenderTargetMipmap(ye))}A.setRenderTarget(xe,Te,Le),A.setClearColor(V,se),at!==void 0&&(q.viewport=at),A.toneMapping=Ke}function Wr(E,U,K){const q=U.isScene===!0?U.overrideMaterial:null;for(let X=0,ye=E.length;X<ye;X++){const Re=E[X],{object:xe,geometry:Te,group:Le}=Re;let Ke=Re.material;Ke.allowOverride===!0&&q!==null&&(Ke=q),xe.layers.test(K.layers)&&Qd(xe,U,K,Te,Ke,Le)}}function Qd(E,U,K,q,X,ye){L!==null&&X.isNodeMaterial&&L.setObject(E,X),E.onBeforeRender(A,U,K,q,X,ye),E.modelViewMatrix.multiplyMatrices(K.matrixWorldInverse,E.matrixWorld),E.normalMatrix.getNormalMatrix(E.modelViewMatrix),X.onBeforeRender(A,U,K,q,E,ye),X.transparent===!0&&X.side===Nn&&X.forceSinglePass===!1?(X.side=fn,X.needsUpdate=!0,A.renderBufferDirect(K,U,q,X,E,ye),X.side=ls,X.needsUpdate=!0,A.renderBufferDirect(K,U,q,X,E,ye),X.side=Nn):A.renderBufferDirect(K,U,q,X,E,ye),E.onAfterRender(A,U,K,q,X,ye)}function eu(E){let U=0;for(const K of E)K.texture!==null&&U++;return U}function Ua(E,U,K){U.isScene!==!0&&(U=Gt);const q=Ue.get(E),X=T.state.lights,ye=T.state.shadowsArray,Re=X.state.version,xe=te.getParameters(E,X.state,ye,U,K,T.state.lightProbeGridArray),Te=te.getProgramCacheKey(xe);let Le=q.programs;q.environment=E.isMeshStandardMaterial||E.isMeshLambertMaterial||E.isMeshPhongMaterial?U.environment:null,q.fog=U.fog;const Ke=E.isMeshStandardMaterial||E.isMeshLambertMaterial&&!E.envMap||E.isMeshPhongMaterial&&!E.envMap;q.envMap=P.get(E.envMap||q.environment,Ke),q.envMapRotation=q.environment!==null&&E.envMap===null?U.environmentRotation:E.envMapRotation,Le===void 0&&(E.addEventListener("dispose",bt),Le=new Map,q.programs=Le,q.programVariants=new Map);let at=Le.get(Te);if(at!==void 0){if(q.currentProgram===at&&q.lightsStateVersion===Re)return nu(E,xe),at}else xe.uniforms=te.getUniforms(E),L!==null&&E.isNodeMaterial&&L.build(E,K,xe),E.onBeforeCompile(xe,A),at=te.acquireProgram(xe,Te),Le.set(Te,at),q.uniforms=xe.uniforms;const Ce=q.uniforms;return(!E.isShaderMaterial&&!E.isRawShaderMaterial||E.clipping===!0)&&(Ce.clippingPlanes=Z.uniform),nu(E,xe),q.needsLights=F0(E),q.lightsStateVersion=Re,q.needsLights&&(Ce.ambientLightColor.value=X.state.ambient,Ce.lightProbe.value=X.state.probe,Ce.sunLights.value=X.state.sun,Ce.sunLightShadows.value=X.state.sunShadow,Ce.directionalLights.value=X.state.directional,Ce.directionalLightShadows.value=X.state.directionalShadow,Ce.spotLights.value=X.state.spot,Ce.spotLightShadows.value=X.state.spotShadow,Ce.rectAreaLights.value=X.state.rectArea,Ce.ltc_1.value=X.state.rectAreaLTC1,Ce.ltc_2.value=X.state.rectAreaLTC2,Ce.pointLights.value=X.state.point,Ce.pointLightShadows.value=X.state.pointShadow,Ce.hemisphereLights.value=X.state.hemi,Ce.sunShadowMatrix.value=X.state.sunShadowMatrix,Ce.sunShadowCascade.value=X.state.sunShadowCascade,Ce.directionalShadowMatrix.value=X.state.directionalShadowMatrix,Ce.spotLightMatrix.value=X.state.spotLightMatrix,Ce.spotLightMap.value=X.state.spotLightMap,Ce.pointShadowMatrix.value=X.state.pointShadowMatrix),q.numLightProbeGrids=eu(T.state.lightProbeGridArray),q.currentProgram=at,q.uniformsList=null,at}function L0(E,U,K,q,X){const ye=Ue.get(E),Re=ye.currentProgram.id+","+q+","+X;let xe=ye.programVariants.get(Re);return xe===void 0?(xe=Ua(E,U,K),ye.programVariants.set(Re,xe)):(ye.currentProgram=xe,ye.uniformsList=null,ye.outputColorSpace=q,ye.toneMapping=X),xe}function tu(E){if(E.uniformsList===null){const U=E.currentProgram.getUniforms();E.uniformsList=qo.seqWithValue(U.seq,E.uniforms)}return E.uniformsList}function nu(E,U){const K=Ue.get(E);K.outputColorSpace=U.outputColorSpace,K.batching=U.batching,K.batchingColor=U.batchingColor,K.instancing=U.instancing,K.instancingColor=U.instancingColor,K.instancingMorph=U.instancingMorph,K.skinning=U.skinning,K.morphTargets=U.morphTargets,K.morphNormals=U.morphNormals,K.morphColors=U.morphColors,K.morphTargetsCount=U.morphTargetsCount,K.numClippingPlanes=U.numClippingPlanes,K.numIntersection=U.numClipIntersection,K.vertexAlphas=U.vertexAlphas,K.vertexTangents=U.vertexTangents,K.toneMapping=U.toneMapping}function I0(E,U,K,q,X){U.isScene!==!0&&(U=Gt),Ge.resetTextureUnits();const ye=U.fog,Re=q.isMeshStandardMaterial||q.isMeshLambertMaterial||q.isMeshPhongMaterial?U.environment:null,xe=J===null?A.outputColorSpace:J.isXRRenderTarget===!0?J.texture.colorSpace:st.workingColorSpace,Te=q.isMeshStandardMaterial||q.isMeshLambertMaterial&&!q.envMap||q.isMeshPhongMaterial&&!q.envMap,Le=P.get(q.envMap||Re,Te),Ke=q.vertexColors===!0&&!!K.attributes.color&&K.attributes.color.itemSize===4,at=!!K.attributes.tangent&&(!!q.normalMap||q.anisotropy>0),Ce=!!K.morphAttributes.position,rt=!!K.morphAttributes.normal,Ut=!!K.morphAttributes.color;let wt=qi;q.toneMapped&&(J===null||J.isXRRenderTarget===!0)&&(wt=A.toneMapping);const yt=K.morphAttributes.position||K.morphAttributes.normal||K.morphAttributes.color,ln=yt!==void 0?yt.length:0,Pe=Ue.get(q),pn=T.state.lights;if(Ve===!0&&(lt===!0||E!==j)){const Pt=E===j&&q.id===G;Z.setState(q,E,Pt)}let pt=!1,ps=!1;q.version===Pe.__version?Pe.needsLights&&Pe.lightsStateVersion!==pn.state.version||X.isBatchedMesh&&Pe.batching===!1||!X.isBatchedMesh&&Pe.batching===!0||X.isBatchedMesh&&Pe.batchingColor===!0&&X._colorsTexture===null||X.isBatchedMesh&&Pe.batchingColor===!1&&X._colorsTexture!==null||X.isInstancedMesh&&Pe.instancing===!1||!X.isInstancedMesh&&Pe.instancing===!0||X.isSkinnedMesh&&Pe.skinning===!1||!X.isSkinnedMesh&&Pe.skinning===!0||X.isInstancedMesh&&Pe.instancingColor===!0&&X.instanceColor===null||X.isInstancedMesh&&Pe.instancingColor===!1&&X.instanceColor!==null||X.isInstancedMesh&&Pe.instancingMorph===!0&&X.morphTexture===null||X.isInstancedMesh&&Pe.instancingMorph===!1&&X.morphTexture!==null||Pe.envMap!==Le||q.fog===!0&&Pe.fog!==ye||Pe.numClippingPlanes!==void 0&&(Pe.numClippingPlanes!==Z.numPlanes||Pe.numIntersection!==Z.numIntersection)||Pe.vertexAlphas!==Ke||Pe.vertexTangents!==at||Pe.morphTargets!==Ce||Pe.morphNormals!==rt||Pe.morphColors!==Ut||Pe.morphTargetsCount!==ln||Pe.numLightProbeGrids!==eu(T.state.lightProbeGridArray)?pt=!0:(Pe.outputColorSpace!==xe||Pe.toneMapping!==wt)&&(ps=!0):(pt=!0,Pe.__version=q.version);let cn=Pe.currentProgram;(pt===!0||ps===!0)&&(cn=ps===!0?L0(q,U,X,xe,wt):Ua(q,U,X),L&&q.isNodeMaterial&&L.onUpdateProgram(q,cn,Pe));let qr=!1,Ki=!1,ms=!1;const dt=cn.getUniforms(),rn=Pe.uniforms;if(ge.useProgram(cn.program)&&(qr=!0,Ki=!0,ms=!0),q.id!==G&&(G=q.id,Ki=!0),qr||j!==E){ge.buffers.depth.getReversed()&&E.reversedDepth!==!0&&(E._reversedDepth=!0,E.updateProjectionMatrix()),dt.setValue(B,"projectionMatrix",E.projectionMatrix),dt.setValue(B,"viewMatrix",E.matrixWorldInverse);const Zt=dt.map.cameraPosition;Zt!==void 0&&Zt.setValue(B,an.setFromMatrixPosition(E.matrixWorld)),ft.logarithmicDepthBuffer&&dt.setValue(B,"logDepthBufFC",2/(Math.log(E.far+1)/Math.LN2)),(q.isMeshPhongMaterial||q.isMeshToonMaterial||q.isMeshLambertMaterial||q.isMeshBasicMaterial||q.isMeshStandardMaterial||q.isShaderMaterial)&&dt.setValue(B,"isOrthographic",E.isOrthographicCamera===!0),j!==E&&(j=E,Ki=!0,ms=!0)}if(Pe.needsLights&&(pn.state.sunShadowMap.length>0&&dt.setValue(B,"sunShadowMap",pn.state.sunShadowMap,Ge),pn.state.directionalShadowMap.length>0&&dt.setValue(B,"directionalShadowMap",pn.state.directionalShadowMap,Ge),pn.state.spotShadowMap.length>0&&dt.setValue(B,"spotShadowMap",pn.state.spotShadowMap,Ge),pn.state.pointShadowMap.length>0&&dt.setValue(B,"pointShadowMap",pn.state.pointShadowMap,Ge)),X.isSkinnedMesh){dt.setOptional(B,X,"bindMatrix"),dt.setOptional(B,X,"bindMatrixInverse");const Pt=X.skeleton;Pt&&(Pt.boneTexture===null&&Pt.computeBoneTexture(),dt.setValue(B,"boneTexture",Pt.boneTexture,Ge))}X.isBatchedMesh&&(dt.setOptional(B,X,"batchingTexture"),dt.setValue(B,"batchingTexture",X._matricesTexture,Ge),dt.setOptional(B,X,"batchingIdTexture"),dt.setValue(B,"batchingIdTexture",X._indirectTexture,Ge),dt.setOptional(B,X,"batchingColorTexture"),X._colorsTexture!==null&&dt.setValue(B,"batchingColorTexture",X._colorsTexture,Ge));const Qn=K.morphAttributes;if((Qn.position!==void 0||Qn.normal!==void 0||Qn.color!==void 0)&&Q.update(X,K,cn),(Ki||Pe.receiveShadow!==X.receiveShadow)&&(Pe.receiveShadow=X.receiveShadow,dt.setValue(B,"receiveShadow",X.receiveShadow)),(q.isMeshStandardMaterial||q.isMeshLambertMaterial||q.isMeshPhongMaterial)&&q.envMap===null&&U.environment!==null&&(rn.envMapIntensity.value=U.environmentIntensity),rn.dfgLUT!==void 0&&(rn.dfgLUT.value=d2()),Ki){if(dt.setValue(B,"toneMappingExposure",A.toneMappingExposure),Pe.needsLights&&N0(rn,ms),ye&&q.fog===!0&&de.refreshFogUniforms(rn,ye),de.refreshMaterialUniforms(rn,q,le,we,T.state.transmissionRenderTarget[E.id]),Pe.needsLights&&Pe.numLightProbeGrids>0){const Pt=v;let Zt=0;for(const Ti of T.state.lightProbeGridArray)Ti.texture!==null&&(Pt.textures[Zt]=Ti.texture,Pt.min[Zt]=Ti.boundingBox.min,Pt.max[Zt]=Ti.boundingBox.max,Pt.resolution[Zt]=Ti.resolution,Zt++);for(const Ti in Pt)Pt[Ti].length=Zt;rn.probesSH.value=Pt.textures,rn.probesMin.value=Pt.min,rn.probesMax.value=Pt.max,rn.probesResolution.value=Pt.resolution}qo.upload(B,tu(Pe),rn,Ge)}if(q.isShaderMaterial&&q.uniformsNeedUpdate===!0&&(qo.upload(B,tu(Pe),rn,Ge),q.uniformsNeedUpdate=!1),q.isSpriteMaterial&&dt.setValue(B,"center",X.center),dt.setValue(B,"modelViewMatrix",X.modelViewMatrix),dt.setValue(B,"normalMatrix",X.normalMatrix),dt.setValue(B,"modelMatrix",X.matrixWorld),q.uniformsGroups!==void 0){const Pt=q.uniformsGroups;for(let Zt=0,Ti=Pt.length;Zt<Ti;Zt++){const su=Pt[Zt];Oe.update(su,cn),Oe.bind(su,cn)}}return cn}function N0(E,U){E.ambientLightColor.needsUpdate=U,E.lightProbe.needsUpdate=U,E.sunLights.needsUpdate=U,E.sunLightShadows.needsUpdate=U,E.directionalLights.needsUpdate=U,E.directionalLightShadows.needsUpdate=U,E.pointLights.needsUpdate=U,E.pointLightShadows.needsUpdate=U,E.spotLights.needsUpdate=U,E.spotLightShadows.needsUpdate=U,E.rectAreaLights.needsUpdate=U,E.hemisphereLights.needsUpdate=U}function F0(E){return E.isMeshLambertMaterial||E.isMeshToonMaterial||E.isMeshPhongMaterial||E.isMeshStandardMaterial||E.isShadowMaterial||E.isShaderMaterial&&E.lights===!0}this.getActiveCubeFace=function(){return z},this.getActiveMipmapLevel=function(){return H},this.getRenderTarget=function(){return J},this.setRenderTargetTextures=function(E,U,K){const q=Ue.get(E);q.__autoAllocateDepthBuffer=E.resolveDepthBuffer===!1,q.__autoAllocateDepthBuffer===!1&&(q.__useRenderToTexture=!1),Ue.get(E.texture).__webglTexture=U,Ue.get(E.depthTexture).__webglTexture=q.__autoAllocateDepthBuffer?void 0:K,q.__hasExternalTextures=!0},this.setRenderTargetFramebuffer=function(E,U){const K=Ue.get(E);K.__webglFramebuffer=U,K.__useDefaultFramebuffer=U===void 0},this.setRenderTarget=function(E,U=0,K=0){J=E,z=U,H=K;let q=null,X=!1,ye=!1;if(E){const xe=Ue.get(E);if(xe.__useDefaultFramebuffer!==void 0){ge.bindFramebuffer(B.FRAMEBUFFER,xe.__webglFramebuffer),ee.copy(E.viewport),he.copy(E.scissor),re=E.scissorTest,ge.viewport(ee),ge.scissor(he),ge.setScissorTest(re),G=-1;return}else if(xe.__webglFramebuffer===void 0)Ge.setupRenderTarget(E);else if(xe.__hasExternalTextures)Ge.rebindTextures(E,Ue.get(E.texture).__webglTexture,Ue.get(E.depthTexture).__webglTexture);else if(E.depthBuffer){const Ke=E.depthTexture;if(xe.__boundDepthTexture!==Ke){if(Ke!==null&&Ue.has(Ke)&&(E.width!==Ke.image.width||E.height!==Ke.image.height))throw new Error("THREE.WebGLRenderer: Attached DepthTexture is initialized to the incorrect size.");Ge.setupDepthRenderbuffer(E)}}const Te=E.texture;(Te.isData3DTexture||Te.isDataArrayTexture||Te.isCompressedArrayTexture)&&(ye=!0);const Le=Ue.get(E).__webglFramebuffer;E.isWebGLCubeRenderTarget?(Array.isArray(Le[U])?q=Le[U][K]:q=Le[U],X=!0):E.samples>0&&Ge.useMultisampledRTT(E)===!1?q=Ue.get(E).__webglMultisampledFramebuffer:Array.isArray(Le)?q=Le[K]:q=Le,ee.copy(E.viewport),he.copy(E.scissor),re=E.scissorTest}else ee.copy(ie).multiplyScalar(le).floor(),he.copy(ae).multiplyScalar(le).floor(),re=Fe;if(K!==0&&(q=F),ge.bindFramebuffer(B.FRAMEBUFFER,q)&&ge.drawBuffers(E,q),ge.viewport(ee),ge.scissor(he),ge.setScissorTest(re),X){const xe=Ue.get(E.texture);B.framebufferTexture2D(B.FRAMEBUFFER,B.COLOR_ATTACHMENT0,B.TEXTURE_CUBE_MAP_POSITIVE_X+U,xe.__webglTexture,K)}else if(ye){const xe=U;for(let Te=0;Te<E.textures.length;Te++){const Le=Ue.get(E.textures[Te]);B.framebufferTextureLayer(B.FRAMEBUFFER,B.COLOR_ATTACHMENT0+Te,Le.__webglTexture,K,xe)}}else if(E!==null&&K!==0){const xe=Ue.get(E.texture);B.framebufferTexture2D(B.FRAMEBUFFER,B.COLOR_ATTACHMENT0,B.TEXTURE_2D,xe.__webglTexture,K)}G=-1};function iu(E){const U=Ue.get(E);return(U.__readFormat!==E.format||U.__readType!==E.type)&&(U.__readFormat=E.format,U.__readType=E.type,U.__formatReadable=ft.textureFormatReadable(E.format),U.__typeReadable=ft.textureTypeReadable(E.type)),U}this.readRenderTargetPixels=function(E,U,K,q,X,ye,Re,xe=0){if(!(E&&E.isWebGLRenderTarget)){We("WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");return}let Te=Ue.get(E).__webglFramebuffer;if(E.isWebGLCubeRenderTarget&&Re!==void 0&&(Te=Te[Re],Array.isArray(Te)&&(Te=Te[0])),Te){ge.bindFramebuffer(B.FRAMEBUFFER,Te);try{const Le=E.textures[xe],Ke=Le.format,at=Le.type;E.textures.length>1&&B.readBuffer(B.COLOR_ATTACHMENT0+xe);const Ce=iu(Le);if(Ce.__formatReadable===!1){We("WebGLRenderer.readRenderTargetPixels: renderTarget is not in RGBA or implementation defined format.");return}if(Ce.__typeReadable===!1){We("WebGLRenderer.readRenderTargetPixels: renderTarget is not in UnsignedByteType or implementation defined type.");return}U>=0&&U<=E.width-q&&K>=0&&K<=E.height-X&&B.readPixels(U,K,q,X,fe.convert(Ke),fe.convert(at),ye)}finally{const Le=J!==null?Ue.get(J).__webglFramebuffer:null;ge.bindFramebuffer(B.FRAMEBUFFER,Le)}}},this.readRenderTargetPixelsAsync=async function(E,U,K,q,X,ye,Re,xe=0){if(!(E&&E.isWebGLRenderTarget))throw new Error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");let Te=Ue.get(E).__webglFramebuffer;if(E.isWebGLCubeRenderTarget&&Re!==void 0&&(Te=Te[Re],Array.isArray(Te)&&(Te=Te[0])),Te)if(U>=0&&U<=E.width-q&&K>=0&&K<=E.height-X){ge.bindFramebuffer(B.FRAMEBUFFER,Te);const Le=E.textures[xe],Ke=Le.format,at=Le.type;E.textures.length>1&&B.readBuffer(B.COLOR_ATTACHMENT0+xe);const Ce=iu(Le);if(Ce.__formatReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in RGBA or implementation defined format.");if(Ce.__typeReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in UnsignedByteType or implementation defined type.");const rt=B.createBuffer();B.bindBuffer(B.PIXEL_PACK_BUFFER,rt),B.bufferData(B.PIXEL_PACK_BUFFER,ye.byteLength,B.STREAM_READ),B.readPixels(U,K,q,X,fe.convert(Ke),fe.convert(at),0),B.bindBuffer(B.PIXEL_PACK_BUFFER,null);const Ut=J!==null?Ue.get(J).__webglFramebuffer:null;ge.bindFramebuffer(B.FRAMEBUFFER,Ut);const wt=B.fenceSync(B.SYNC_GPU_COMMANDS_COMPLETE,0);return B.flush(),await k1(B,wt,4),B.bindBuffer(B.PIXEL_PACK_BUFFER,rt),B.getBufferSubData(B.PIXEL_PACK_BUFFER,0,ye),B.bindBuffer(B.PIXEL_PACK_BUFFER,null),B.deleteBuffer(rt),B.deleteSync(wt),ye}else throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: requested read bounds are out of range.")},this.copyFramebufferToTexture=function(E,U=null,K=0){const q=Math.pow(2,-K),X=Math.floor(E.image.width*q),ye=Math.floor(E.image.height*q),Re=U!==null?U.x:0,xe=U!==null?U.y:0;Ge.setTexture2D(E,0),B.copyTexSubImage2D(B.TEXTURE_2D,K,0,0,Re,xe,X,ye),ge.unbindTexture()},this.copyTextureToTexture=function(E,U,K=null,q=null,X=0,ye=0){let Re,xe,Te,Le,Ke,at,Ce,rt,Ut;const wt=E.isCompressedTexture?E.mipmaps[ye]:E.image;if(K!==null)Re=K.max.x-K.min.x,xe=K.max.y-K.min.y,Te=K.isBox3?K.max.z-K.min.z:1,Le=K.min.x,Ke=K.min.y,at=K.isBox3?K.min.z:0;else{const dt=Math.pow(2,-X);Re=Math.floor(wt.width*dt),xe=Math.floor(wt.height*dt),E.isDataArrayTexture?Te=wt.depth:E.isData3DTexture?Te=Math.floor(wt.depth*dt):Te=1,Le=0,Ke=0,at=0}q!==null?(Ce=q.x,rt=q.y,Ut=q.z):(Ce=0,rt=0,Ut=0);const yt=fe.convert(U.format),ln=fe.convert(U.type);let Pe;U.isData3DTexture?(Ge.setTexture3D(U,0),Pe=B.TEXTURE_3D):U.isDataArrayTexture||U.isCompressedArrayTexture?(Ge.setTexture2DArray(U,0),Pe=B.TEXTURE_2D_ARRAY):(Ge.setTexture2D(U,0),Pe=B.TEXTURE_2D),ge.activeTexture(B.TEXTURE0),ge.pixelStorei(B.UNPACK_FLIP_Y_WEBGL,U.flipY),ge.pixelStorei(B.UNPACK_PREMULTIPLY_ALPHA_WEBGL,U.premultiplyAlpha),ge.pixelStorei(B.UNPACK_ALIGNMENT,U.unpackAlignment);const pn=ge.getParameter(B.UNPACK_ROW_LENGTH),pt=ge.getParameter(B.UNPACK_IMAGE_HEIGHT),ps=ge.getParameter(B.UNPACK_SKIP_PIXELS),cn=ge.getParameter(B.UNPACK_SKIP_ROWS),qr=ge.getParameter(B.UNPACK_SKIP_IMAGES);ge.pixelStorei(B.UNPACK_ROW_LENGTH,wt.width),ge.pixelStorei(B.UNPACK_IMAGE_HEIGHT,wt.height),ge.pixelStorei(B.UNPACK_SKIP_PIXELS,Le),ge.pixelStorei(B.UNPACK_SKIP_ROWS,Ke),ge.pixelStorei(B.UNPACK_SKIP_IMAGES,at);const Ki=E.isDataArrayTexture||E.isData3DTexture,ms=U.isDataArrayTexture||U.isData3DTexture;if(E.isDepthTexture){const dt=Ue.get(E),rn=Ue.get(U),Qn=Ue.get(dt.__renderTarget),Pt=Ue.get(rn.__renderTarget);ge.bindFramebuffer(B.READ_FRAMEBUFFER,Qn.__webglFramebuffer),ge.bindFramebuffer(B.DRAW_FRAMEBUFFER,Pt.__webglFramebuffer);for(let Zt=0;Zt<Te;Zt++)Ki&&(B.framebufferTextureLayer(B.READ_FRAMEBUFFER,B.COLOR_ATTACHMENT0,Ue.get(E).__webglTexture,X,at+Zt),B.framebufferTextureLayer(B.DRAW_FRAMEBUFFER,B.COLOR_ATTACHMENT0,Ue.get(U).__webglTexture,ye,Ut+Zt)),B.blitFramebuffer(Le,Ke,Le+Re,Ke+xe,Ce,rt,Ce+Re,rt+xe,B.DEPTH_BUFFER_BIT,B.NEAREST);ge.bindFramebuffer(B.READ_FRAMEBUFFER,null),ge.bindFramebuffer(B.DRAW_FRAMEBUFFER,null)}else if(X!==0||E.isRenderTargetTexture||Ue.has(E)){const dt=Ue.get(E),rn=Ue.get(U);ge.bindFramebuffer(B.READ_FRAMEBUFFER,C),ge.bindFramebuffer(B.DRAW_FRAMEBUFFER,k);for(let Qn=0;Qn<Te;Qn++)Ki?B.framebufferTextureLayer(B.READ_FRAMEBUFFER,B.COLOR_ATTACHMENT0,dt.__webglTexture,X,at+Qn):B.framebufferTexture2D(B.READ_FRAMEBUFFER,B.COLOR_ATTACHMENT0,B.TEXTURE_2D,dt.__webglTexture,X),ms?B.framebufferTextureLayer(B.DRAW_FRAMEBUFFER,B.COLOR_ATTACHMENT0,rn.__webglTexture,ye,Ut+Qn):B.framebufferTexture2D(B.DRAW_FRAMEBUFFER,B.COLOR_ATTACHMENT0,B.TEXTURE_2D,rn.__webglTexture,ye),X!==0?B.blitFramebuffer(Le,Ke,Le+Re,Ke+xe,Ce,rt,Ce+Re,rt+xe,B.COLOR_BUFFER_BIT,B.NEAREST):ms?B.copyTexSubImage3D(Pe,ye,Ce,rt,Ut+Qn,Le,Ke,Re,xe):B.copyTexSubImage2D(Pe,ye,Ce,rt,Le,Ke,Re,xe);ge.bindFramebuffer(B.READ_FRAMEBUFFER,null),ge.bindFramebuffer(B.DRAW_FRAMEBUFFER,null)}else ms?E.isDataTexture||E.isData3DTexture?B.texSubImage3D(Pe,ye,Ce,rt,Ut,Re,xe,Te,yt,ln,wt.data):U.isCompressedArrayTexture?B.compressedTexSubImage3D(Pe,ye,Ce,rt,Ut,Re,xe,Te,yt,wt.data):B.texSubImage3D(Pe,ye,Ce,rt,Ut,Re,xe,Te,yt,ln,wt):E.isDataTexture?B.texSubImage2D(B.TEXTURE_2D,ye,Ce,rt,Re,xe,yt,ln,wt.data):E.isCompressedTexture?B.compressedTexSubImage2D(B.TEXTURE_2D,ye,Ce,rt,wt.width,wt.height,yt,wt.data):B.texSubImage2D(B.TEXTURE_2D,ye,Ce,rt,Re,xe,yt,ln,wt);ge.pixelStorei(B.UNPACK_ROW_LENGTH,pn),ge.pixelStorei(B.UNPACK_IMAGE_HEIGHT,pt),ge.pixelStorei(B.UNPACK_SKIP_PIXELS,ps),ge.pixelStorei(B.UNPACK_SKIP_ROWS,cn),ge.pixelStorei(B.UNPACK_SKIP_IMAGES,qr),ye===0&&U.generateMipmaps===!0&&U.mipmapsAutoUpdate===!0&&B.generateMipmap(Pe),ge.unbindTexture()},this.initRenderTarget=function(E){Ue.get(E).__webglFramebuffer===void 0&&Ge.setupRenderTarget(E)},this.initTexture=function(E){E.isCubeTexture?Ge.setTextureCube(E,0):E.isData3DTexture?Ge.setTexture3D(E,0):E.isDataArrayTexture||E.isCompressedArrayTexture?Ge.setTexture2DArray(E,0):Ge.setTexture2D(E,0),ge.unbindTexture()},this.resetState=function(){z=0,H=0,J=null,ge.reset(),be.reset()},typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}get coordinateSystem(){return ai}get outputColorSpace(){return this._outputColorSpace}set outputColorSpace(e){this._outputColorSpace=e;const t=this.getContext();t.drawingBufferColorSpace=st._getDrawingBufferColorSpace(e),t.unpackColorSpace=st._getUnpackColorSpace()}}class Ld{constructor(){this.isPass=!0,this.enabled=!0,this.needsSwap=!0,this.clear=!1,this.renderToScreen=!1}setSize(){}render(){console.error("THREE.Pass: .render() must be implemented in derived pass.")}dispose(){}}const f2=new Al(-1,1,1,-1,0,1);class p2 extends Yt{constructor(){super(),this.setAttribute("position",new xt([-1,3,0,-1,-1,0,3,-1,0],3)),this.setAttribute("uv",new xt([0,2,0,0,2,0],2))}}const m2=new p2;class Id{constructor(e){this._mesh=new it(m2,e)}dispose(){this._mesh.geometry.dispose()}render(e){e.render(this._mesh,f2)}get material(){return this._mesh.material}set material(e){this._mesh.material=e}}class g2 extends Ld{constructor(e,t="tDiffuse"){super(),this.textureID=t,this.uniforms=null,this.material=null,e instanceof It?(this.uniforms=e.uniforms,this.material=e):e&&(this.uniforms=Gi.clone(e.uniforms),this.material=new It({name:e.name!==void 0?e.name:"unspecified",defines:Object.assign({},e.defines),uniforms:this.uniforms,vertexShader:e.vertexShader,fragmentShader:e.fragmentShader})),this._fsQuad=new Id(this.material)}render(e,t,n){this.uniforms[this.textureID]&&(this.uniforms[this.textureID].value=n.texture),this._fsQuad.material=this.material,this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(t),this.clear&&e.clear(e.autoClearColor,e.autoClearDepth,e.autoClearStencil),this._fsQuad.render(e))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const Wm=`
  float sun(vec3 p) {
    float z = p.z + .36;
    vec2 q = p.xy + vec2(-1.28, .79) * z;
    vec2 edge = abs(q - vec2(-1.21,.89));
    float frame = smoothstep(.0, .065, edge.x) * smoothstep(.0, .07, abs(q.y - .65));
    return frame * (1. - smoothstep(.575, .68, edge.x)) *
      (1. - smoothstep(.66, .745, edge.y)) * smoothstep(0., .08, z) *
      (1. - smoothstep(.25, .85, z));
  }`;class b2 extends g2{needsDepthTexture=!0;lamp=new N;focus(e,t,n,s){this.uniforms.sunScale.value=s,this.uniforms.steps.value=t?12:8,n?n.getWorldPosition(this.lamp):this.lamp.set(-.42,.2,-.1),this.uniforms.focalDistance.value=t?-this.lamp.applyMatrix4(e.matrixWorldInverse).z:0}setDepthTexture(e){this.uniforms.depthMap.value=e}constructor(e){super({uniforms:{steps:{value:12},sunScale:{value:1},focalDistance:{value:0},tDiffuse:{value:null},depthMap:{value:null},unproject:{value:null},world:{value:null}},vertexShader:`
        varying vec2 at;
        void main(){ at = uv; gl_Position = vec4(position.xy,0.,1.); }`,fragmentShader:`
        varying vec2 at;
        uniform sampler2D tDiffuse, depthMap;
        uniform mat4 unproject, world;
        uniform float focalDistance, sunScale;
        uniform int steps;
        ${Wm}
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
        }`}),this.uniforms.unproject.value=e.projectionMatrixInverse,this.uniforms.world.value=e.matrixWorld}}function _2(){const i=new Yt,e=new Float32Array(750);for(let s=0;s<e.length;s++)e[s]=Pr.seededRandom(s+53);i.setAttribute("position",new Tn(e,3));const t=new It({transparent:!0,depthWrite:!1,blending:yr,uniforms:{seconds:{value:0}},vertexShader:`
      uniform float seconds;
      varying float opacity;
      ${Wm}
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
      }`}),n=new Sm(i,t);return n.frustumCulled=!1,n}function v2(){const i=new It({transparent:!0,depthWrite:!1,side:Nn,uniforms:{seconds:{value:0}},vertexShader:`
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
      }`}),e=new it(new Yn(.135,.16),i);return e.position.set(-.205,.165,.127),e}var x2=(function(){var i="b9H79Tebbbe8Fv9Gbb9Gvuuuuueu9Giuuub9Geueu9Giuuueuixkbeeeddddillviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbeY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVbdE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbiL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtblK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WboY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbrl79IV9Rbwq:VZkdbk:XYi5ud9:du8Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaicefhxcj;abad9Uc;WFbGcjdadca0EhmaialfgPar9Rgoadfhsavaoadz:jjjjbgzceVhHcbhOdndninaeaO9nmeaPax9RaD6mdamaeaO9RaOamfgoae6EgAcsfglc9WGhCabaOad2fhXaAcethQaxaDfhiaOaeaoaeao6E9RhLalcl4cifcd4hKazcj;cbfaAfhYcbh8AazcjdfhEaHh3incbh5dnawTmbaxa8Acd4fRbbh5kcbh8Eazcj;cbfhqinaih8Fdndndndna5a8Ecet4ciGgoc9:fPdebdkaPa8F9RaA6mrazcj;cbfa8EaA2fa8FaAz:jjjjb8Aa8FaAfhixdkazcj;cbfa8EaA2fcbaAz:kjjjb8Aa8FhixekaPa8F9RaK6mva8FaKfhidnaCTmbaPai9RcK6mbaocdtc:q:G:cjbfcj:G:cjbawEhaczhrcbhlinargoc9Wfghaqfhrdndndndndndnaaa8Fahco4fRbbalcoG4ciGcdtfydbPDbedvivvvlvkar9cb83bwar9cb83bbxlkarcbaiRbdai8Xbb9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbaqaofgrcGfcbaicdfa8J9c8N1:NfghRbbag9cjjjjjw:dg8J9qE86bbarcVfcbaha8J9c8M1:NfghRbbag9cjjjjjl:dg8J9qE86bbarc7fcbaha8J9c8L1:NfghRbbag9cjjjjjd:dg8J9qE86bbarctfcbaha8J9c8K1:NfghRbbag9cjjjjje:dg8J9qE86bbarc91fcbaha8J9c8J1:NfghRbbag9cjjjj;ab:dg8J9qE86bbarc4fcbaha8J9cg1:NfghRbbag9cjjjja:dg8J9qE86bbarc93fcbaha8J9ch1:NfghRbbag9cjjjjz:dgg9qE86bbarc94fcbahag9ca1:NfghRbbai8Xbe9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbarc95fcbaha8J9c8N1:NfgiRbbag9cjjjjjw:dg8J9qE86bbarc96fcbaia8J9c8M1:NfgiRbbag9cjjjjjl:dg8J9qE86bbarc97fcbaia8J9c8L1:NfgiRbbag9cjjjjjd:dg8J9qE86bbarc98fcbaia8J9c8K1:NfgiRbbag9cjjjjje:dg8J9qE86bbarc99fcbaia8J9c8J1:NfgiRbbag9cjjjj;ab:dg8J9qE86bbarc9:fcbaia8J9cg1:NfgiRbbag9cjjjja:dg8J9qE86bbarcufcbaia8J9ch1:NfgiRbbag9cjjjjz:dgg9qE86bbaiag9ca1:NfhixikaraiRblaiRbbghco4g8Ka8KciSg8KE86bbaqaofgrcGfaiclfa8Kfg8KRbbahcl4ciGg8La8LciSg8LE86bbarcVfa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc7fa8Ka8Lfg8KRbbahciGghahciSghE86bbarctfa8Kahfg8KRbbaiRbeghco4g8La8LciSg8LE86bbarc91fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc4fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc93fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc94fa8Kahfg8KRbbaiRbdghco4g8La8LciSg8LE86bbarc95fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc96fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc97fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc98fa8KahfghRbbaiRbigico4g8Ka8KciSg8KE86bbarc99faha8KfghRbbaicl4ciGg8Ka8KciSg8KE86bbarc9:faha8KfghRbbaicd4ciGg8Ka8KciSg8KE86bbarcufaha8KfgrRbbaiciGgiaiciSgiE86bbaraifhixdkaraiRbwaiRbbghcl4g8Ka8KcsSg8KE86bbaqaofgrcGfaicwfa8Kfg8KRbbahcsGghahcsSghE86bbarcVfa8KahfghRbbaiRbeg8Kcl4g8La8LcsSg8LE86bbarc7faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarctfaha8KfghRbbaiRbdg8Kcl4g8La8LcsSg8LE86bbarc91faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc4faha8KfghRbbaiRbig8Kcl4g8La8LcsSg8LE86bbarc93faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc94faha8KfghRbbaiRblg8Kcl4g8La8LcsSg8LE86bbarc95faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc96faha8KfghRbbaiRbvg8Kcl4g8La8LcsSg8LE86bbarc97faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc98faha8KfghRbbaiRbog8Kcl4g8La8LcsSg8LE86bbarc99faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc9:faha8KfghRbbaiRbrgicl4g8Ka8KcsSg8KE86bbarcufaha8KfgrRbbaicsGgiaicsSgiE86bbaraifhixekarai8Pbw83bwarai8Pbb83bbaiczfhikdnaoaC9pmbalcdfhlaoczfhraPai9RcL0mekkaoaC6moaimexokaCmva8FTmvkaqaAfhqa8Ecefg8Ecl9hmbkdndndndnawTmbasa8Acd4fRbbgociGPlbedrbkaATmdaza8Afh8Fazcj;cbfhhcbh8EaEhaina8FRbbhraahocbhlinaoahalfRbbgqce4cbaqceG9R7arfgr86bbaoadfhoaAalcefgl9hmbkaacefhaa8Fcefh8FahaAfhha8Ecefg8Ecl9hmbxikkaATmeaza8Afhaazcj;cbfhhcbhoceh8EaYh8FinaEaofhlaa8Vbbhrcbhoinala8FaofRbbcwtahaofRbbgqVc;:FiGce4cbaqceG9R7arfgr87bbaladfhlaLaocefgofmbka8FaQfh8FcdhoaacdfhaahaQfhha8EceGhlcbh8EalmbxdkkaATmbaocl4h8Eaza8AfRbbhqcwhoa3hlinalRbbaotaqVhqalcefhlaocwfgoca9hmbkcbhhaEh8FaYhainazcj;cbfahfRbbhrcwhoaahlinalRbbaotarVhralaAfhlaocwfgoca9hmbkara8E94aq7hqcbhoa8Fhlinalaqao486bbalcefhlaocwfgoca9hmbka8Fadfh8FaacefhaahcefghaA9hmbkkaEclfhEa3clfh3a8Aclfg8Aad6mbkaXazcjdfaAad2z:jjjjb8AazazcjdfaAcufad2fadz:jjjjb8AaAaOfhOaihxaimbkc9:hoxdkcbc99aPax9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaok:ysezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecjez:kjjjb8Aav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk:Lvoeue99dud99eud99dndnadcl9hmbaeTmeindndnabcdfgd8Sbb:Yab8Sbbgi:Ygl:l:tabcefgv8Sbbgo:Ygr:l:tgwJbb;:9cawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai86bbdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad86bbdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad86bbabclfhbaecufgembxdkkaeTmbindndnabclfgd8Ueb:Yab8Uebgi:Ygl:l:tabcdfgv8Uebgo:Ygr:l:tgwJb;:FSawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai87ebdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad87ebdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad87ebabcwfhbaecufgembkkk:4ioiue99dud99dud99dnaeTmbcbhiabhlindndnal8Uebgv:YgoJ:ji:1Salcof8UebgrciVgw:Y:vgDNJbbbZJbbb:;avcu9kEMgq:lJbbb9p9DTmbaq:Ohkxekcjjjj94hkkalclf8Uebhvalcdf8UebhxalarcefciGcetfak87ebdndnax:YgqaDNJbbbZJbbb:;axcu9kEMgm:lJbbb9p9DTmbam:Ohxxekcjjjj94hxkabaiarciGgkfcd7cetfax87ebdndnav:YgmaDNJbbbZJbbb:;avcu9kEMgP:lJbbb9p9DTmbaP:Ohvxekcjjjj94hvkalarcufciGcetfav87ebdndnawaw2:ZgPaPMaoaoN:taqaqN:tamamN:tgoJbbbbaoJbbbb9GE:raDNJbbbZMgD:lJbbb9p9DTmbaD:Ohrxekcjjjj94hrkalakcetfar87ebalcwfhlaiclfhiaecufgembkkk9mbdnadcd4ae2gdTmbinababydbgecwtcw91:Yaece91cjjj98Gcjjj;8if::NUdbabclfhbadcufgdmbkkk:Tvirud99eudndnadcl9hmbaeTmeindndnabRbbgiabcefgl8Sbbgvabcdfgo8Sbbgrf9R:YJbbuJabcifgwRbbgdce4adVgDcd4aDVgDcl4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax86bbdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao86bbdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai86bbdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad86bbabclfhbaecufgembxdkkaeTmbindndnab8Vebgiabcdfgl8Uebgvabclfgo8Uebgrf9R:YJbFu9habcofgw8Vebgdce4adVgDcd4aDVgDcl4aDVgDcw4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax87ebdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao87ebdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai87ebdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad87ebabcwfhbaecufgembkkk9teiucbcbyd:K:G:cjbgeabcifc98GfgbBd:K:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaik;LeeeudndnaeabVciGTmbabhixekdndnadcz9pmbabhixekabhiinaiaeydbBdbaiclfaeclfydbBdbaicwfaecwfydbBdbaicxfaecxfydbBdbaeczfheaiczfhiadc9Wfgdcs0mbkkadcl6mbinaiaeydbBdbaeclfheaiclfhiadc98fgdci0mbkkdnadTmbinaiaeRbb86bbaicefhiaecefheadcufgdmbkkabk;aeedudndnabciGTmbabhixekaecFeGc:b:c:ew2hldndnadcz9pmbabhixekabhiinaialBdbaicxfalBdbaicwfalBdbaiclfalBdbaiczfhiadc9Wfgdcs0mbkkadcl6mbinaialBdbaiclfhiadc98fgdci0mbkkdnadTmbinaiae86bbaicefhiadcufgdmbkkabkk83dbcj:Gdk8Kbbbbdbbblbbbwbbbbbbbebbbdbbblbbbwbbbbc:K:Gdkl8W:qbb",e="b9H79TebbbeKl9Gbb9Gvuuuuueu9Giuuub9Geueuixkbbebeeddddilve9Weeeviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbdY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVblE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtboK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbrL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WbwY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbDl79IV9Rbqq:W9Dklbzik94evu8Jjjjjbcz9Rhbcbheincbhdcbhiinabcwfadfaicjuaead4ceGglE86bbaialfhiadcefgdcw9hmbkaeai86b:q:W:cjbaecitab8Piw83i:q:G:cjbaecefgecjd9hmbkk:JBl8Aud97dur978Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaialfgxar9RhodnadTgmmbavaoad;8qbbkaicefhPcj;abad9Uc;WFbGcjdadca0EhsdndndnadTmbaoadfhzcbhHinaeaH9nmdaxaP9RaD6miabaHad2fhOaPaDfhAasaeaH9RaHasfae6EgCcsfgocl4cifcd4hXavcj;cbfaoc9WGgQcetfhLavcj;cbfaQci2fhKavcj;cbfaQfhYcbh8Aaoc;ab6hEincbh3dnawTmbaPa8Acd4fRbbh3kcbh5avcj;cbfh8Eindndndndna3a5cet4ciGgoc9:fPdebdkaxaA9RaQ6mwdnaQTmbavcj;cbfa5aQ2faAaQ;8qbbkaAaCfhAxdkaQTmeavcj;cbfa5aQ2fcbaQ;8kbxekaxaA9RaX6moaoclVcbawEhraAaXfhocbhidnaEmbaxao9Rc;Gb6mbcbhlina8EalfhidndndndndndnaAalco4fRbbgqciGarfPDbedibledibkaipxbbbbbbbbbbbbbbbbpklbxlkaiaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiaopbbbpklbaoczfhoxekaiaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcd4ciGarfPDbedibledibkaiczfpxbbbbbbbbbbbbbbbbpklbxlkaiczfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiczfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiczfaopbbbpklbaoczfhoxekaiczfaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcl4ciGarfPDbedibledibkaicafpxbbbbbbbbbbbbbbbbpklbxlkaicafaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaicafaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaicafaopbbbpklbaoczfhoxekaicafaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqco4arfPDbedibledibkaic8Wfpxbbbbbbbbbbbbbbbbpklbxlkaic8Wfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaoclffaqRb:q:W:cjbfhoxikaic8Wfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaocwffaqRb:q:W:cjbfhoxdkaic8Wfaopbbbpklbaoczfhoxekaic8WfaopbbdaoRbbgicitpbi:q:G:cjbaiRb:q:W:cjbgipsaoRbegqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbaiaocdffaqRb:q:W:cjbfhokalc;abfhialcjefaQ0meaihlaxao9Rc;Fb0mbkkdnaiaQ9pmbaici4hlinaxao9RcK6mwa8EaifhqdndndndndndnaAaico4fRbbalcoG4ciGarfPDbedibledibkaqpxbbbbbbbbbbbbbbbbpkbbxlkaqaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaoclffagRb:q:W:cjbfhoxikaqaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaocwffagRb:q:W:cjbfhoxdkaqaopbbbpkbbaoczfhoxekaqaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpkbbahaocdffagRb:q:W:cjbfhokalcdfhlaiczfgiaQ6mbkkaohAaoTmoka8EaQfh8Ea5cefg5cl9hmbkdndndndnawTmbaza8Acd4fRbbglciGPlbedwbkaQTmdavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep9Ta8Fpxeeeeeeeeeeeeeeeegap9op9Hp9rg8Fa8Jp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ugap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp9Ugap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp9Ugap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9AbbbaladfhlaoczfgoaQ6mbxikkaQTmeavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep:nea8Fpxebebebebebebebebgap9op:bep9rg8Fa8Jp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oegap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp:oegap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp:oegap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9AbbbaladfhlaoczfgoaQ6mbxdkkaQTmbcbhocbalcl4gl9Rc8FGhiavcjdfa8Afhrava8Afpbdbhainaravcj;cbfaofpblbg8JaYaofpblbg8KpmbzeHdOiAlCvXoQrLg8LaLaofpblbg8MaKaofpblbg8NpmbzeHdOiAlCvXoQrLgypmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Faap9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8LaypmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwKDYq8AkEx3m5P8Es8Fg8Ja8Ma8NpmwKDYq8AkEx3m5P8Es8Fg8KpmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9AbbbaradfhraoczfgoaQ6mbkka8Aclfg8Aad6mbkdnaCad2goTmbaOavcjdfao;8qbbkdnammbavavcjdfaCcufad2fad;8qbbkaCaHfhHc9:hoaAhPaAmbxlkkaeTmbaDalfhrcbhocuhlinaralaD9RglfaD6mdasaeao9Raoasfae6Eaofgoae6mbkaial9RhPkcbc99axaP9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaokwbz:bjjjbkNsezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecje;8kbav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk;Toio97eue97aec98Ghedndnadcl9hmbaeTmecbhdinababpbbbgicKp:RecKp:Sep;6eglaicwp:RecKp:Sep;6ealp;Geaiczp:RecKp:Sep;6egvp;Gep;Kep;Legopxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgwp9op9rp;Keglpxbb;:9cbb;:9cbb;:9cbb;:9calalp;Meaoaop;Meavaravawp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFbbbFbbbFbbbFbbbp9oaipxbbbFbbbFbbbFbbbFp9op9qalavp;Mearp;Kecwp:RepxbFbbbFbbbFbbbFbbp9op9qaoavp;Mearp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgDaDpbbbgipxbbbbbbFFbbbbbbFFgwp9oabpbbbgoaipmbediwDqkzHOAKY8AEgvczp:Reczp:Sep;6eglaoaipmlvorxmPsCXQL358E8FpxFubbFubbFubbFubbp9op;6eavczp:Sep;6egvp;Gealp;Gep;Kep;Legipxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgqp9op9rp;Keglpxb;:FSb;:FSb;:FSb;:FSalalp;Meaiaip;Meavaravaqp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFFbbFFbbFFbbFFbbp9oaiavp;Mearp;Keczp:Rep9qgialavp;Mearp;KepxFFbbFFbbFFbbFFbbp9oglpmwDKYqk8AExm35Ps8E8Fp9qpkbbabaoawp9oaialpmbezHdiOAlvCXorQLp9qpkbbabcafhbadclfgdae6mbkkk;2ileue97euo97dnaec98GgiTmbcbheinabcKfpx:ji:1S:ji:1S:ji:1S:ji:1SabpbbbglabczfgvpbbbgopmlvorxmPsCXQL358E8Fgrczp:Segwpxibbbibbbibbbibbbp9qp;6egDp;NegqaDaDp;MegDaDp;KealaopmbediwDqkzHOAKY8AEgDczp:Reczp:Sep;6eglalp;MeaDczp:Sep;6egoaop;Mearczp:Reczp:Sep;6egrarp;Mep;Kep;Kep;Lepxbbbbbbbbbbbbbbbbp:4ep;Jep;Mepxbbn0bbn0bbn0bbn0gDp;KepxFFbbFFbbFFbbFFbbgkp9oaqaop;MeaDp;Keczp:Rep9qgoaqalp;MeaDp;Keakp9oaqarp;MeaDp;Keczp:Rep9qgDpmwDKYqk8AExm35Ps8E8Fglp5eawclp:RegqpEi:T:j83ibavalp5baqpEd:T:j83ibabcwfaoaDpmbezHdiOAlvCXorQLgDp5eaqpEe:T:j83ibabaDp5baqpEb:T:j83ibabcafhbaeclfgeai6mbkkkuee97dnadcd4ae2c98GgeTmbcbhdinababpbbbgicwp:Recwp:Sep;6eaicep:SepxbbjFbbjFbbjFbbjFp9opxbbjZbbjZbbjZbbjZp:Uep;Mepkbbabczfhbadclfgdae6mbkkk:Sodw97euaec98Ghedndnadcl9hmbaeTmecbhdinabpxbbuJbbuJbbuJbbuJabpbbbgicKp:TeglaicYp:Tep9qgvcdp:Teavp9qgvclp:Teavp9qgop;6ep;Negvaicwp:RecKp:SegraipxFbbbFbbbFbbbFbbbgwp9ogDp:Uep;6ep;Mepxbbn0bbn0bbn0bbn0gqp;Kecwp:RepxbFbbbFbbbFbbbFbbp9oavaDarp:Xeaiczp:RecKp:Segip:Uep;6ep;Meaqp;Keawp9op9qavaDaraip:Uep:Xep;6ep;Meaqp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qavaoalcep:Rep9oalpxebbbebbbebbbebbbp9op9qp;6ep;Meaqp;KecKp:Rep9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgkpxbFu9hbFu9hbFu9hbFu9habpbbbglakpbbbgrpmlvorxmPsCXQL358E8Fgvczp:TegqavcHp:Tep9qgicdp:Teaip9qgiclp:Teaip9qgicwp:Teaip9qgop;6ep;NegialarpmbediwDqkzHOAKY8AEgDpxFFbbFFbbFFbbFFbbglp9ograDczp:Segwp:Ueavczp:Reczp:SegDp:Xep;6ep;Mepxbbn0bbn0bbn0bbn0gvp;Kealp9oaiarawaDp:Uep:Xep;6ep;Meavp;Keczp:Rep9qgwaiaoaqcep:Rep9oaqpxebbbebbbebbbebbbp9op9qp;6ep;Meavp;Keczp:ReaiaDarp:Uep;6ep;Meavp;Kealp9op9qgipmwDKYqk8AExm35Ps8E8FpkbbabawaipmbezHdiOAlvCXorQLpkbbabcafhbadclfgdae6mbkkk9teiucbcbydj:G:cjbgeabcifc98GfgbBdj:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaikkxebcj:Gdklz:zbb",t=new Uint8Array([0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,3,2,0,0,5,3,1,0,1,12,1,0,10,22,2,12,0,65,0,65,0,65,0,252,10,0,0,11,7,0,65,0,253,15,26,11]),n=new Uint8Array([32,0,65,2,1,106,34,33,3,128,11,4,13,64,6,253,10,7,15,116,127,5,8,12,40,16,19,54,20,9,27,255,113,17,42,67,24,23,146,148,18,14,22,45,70,69,56,114,101,21,25,63,75,136,108,28,118,29,73,115]);if(typeof WebAssembly!="object")return{supported:!1};var s=WebAssembly.validate(t)?o(e):o(i),a,r=WebAssembly.instantiate(s,{}).then(function(p){a=p.instance,a.exports.__wasm_call_ctors()});function o(p){for(var x=new Uint8Array(p.length),y=0;y<p.length;++y){var v=p.charCodeAt(y);x[y]=v>96?v-97:v>64?v-39:v+4}for(var S=0,y=0;y<p.length;++y)x[S++]=x[y]<60?n[x[y]]:(x[y]-60)*64+x[++y];return x.buffer.slice(0,S)}function l(p,x,y,v,S,T,_){var M=p.exports.sbrk,D=v+3&-4,A=M(D*S),R=M(T.length),L=new Uint8Array(p.exports.memory.buffer);L.set(T,R);var F=x(A,v,S,R,T.length);if(F==0&&_&&_(A,D,S),y.set(L.subarray(A,A+v*S)),M(A-M(0)),F!=0)throw new Error("Malformed buffer data: "+F)}var c={NONE:"",OCTAHEDRAL:"meshopt_decodeFilterOct",QUATERNION:"meshopt_decodeFilterQuat",EXPONENTIAL:"meshopt_decodeFilterExp",COLOR:"meshopt_decodeFilterColor"},h={ATTRIBUTES:"meshopt_decodeVertexBuffer",TRIANGLES:"meshopt_decodeIndexBuffer",INDICES:"meshopt_decodeIndexSequence"},d=[],u=0;function f(p){var x={object:new Worker(p),pending:0,requests:{}};return x.object.onmessage=function(y){var v=y.data;x.pending-=v.count,x.requests[v.id][v.action](v.value),delete x.requests[v.id]},x}function g(p){for(var x="self.ready = WebAssembly.instantiate(new Uint8Array(["+new Uint8Array(s)+"]), {}).then(function(result) { result.instance.exports.__wasm_call_ctors(); return result.instance; });self.onmessage = "+m.name+";"+l.toString()+m.toString(),y=new Blob([x],{type:"text/javascript"}),v=URL.createObjectURL(y),S=d.length;S<p;++S)d[S]=f(v);for(var S=p;S<d.length;++S)d[S].object.postMessage({});d.length=p,URL.revokeObjectURL(v)}function b(p,x,y,v,S){for(var T=d[0],_=1;_<d.length;++_)d[_].pending<T.pending&&(T=d[_]);return new Promise(function(M,D){var A=new Uint8Array(y),R=++u;T.pending+=p,T.requests[R]={resolve:M,reject:D},T.object.postMessage({id:R,count:p,size:x,source:A,mode:v,filter:S},[A.buffer])})}function m(p){var x=p.data;self.ready.then(function(y){if(!x.id)return self.close();try{var v=new Uint8Array(x.count*x.size);l(y,y.exports[x.mode],v,x.count,x.size,x.source,y.exports[x.filter]),self.postMessage({id:x.id,count:x.count,action:"resolve",value:v},[v.buffer])}catch(S){self.postMessage({id:x.id,count:x.count,action:"reject",value:S})}})}return{ready:r,supported:!0,useWorkers:function(p){g(p)},decodeVertexBuffer:function(p,x,y,v,S){l(a,a.exports.meshopt_decodeVertexBuffer,p,x,y,v,a.exports[c[S]])},decodeIndexBuffer:function(p,x,y,v){l(a,a.exports.meshopt_decodeIndexBuffer,p,x,y,v)},decodeIndexSequence:function(p,x,y,v){l(a,a.exports.meshopt_decodeIndexSequence,p,x,y,v)},decodeGltfBuffer:function(p,x,y,v,S,T){l(a,a.exports[h[S]],p,x,y,v,a.exports[c[T]])},decodeGltfBufferAsync:function(p,x,y,v,S){return d.length>0?b(p,x,y,h[v],c[S]):r.then(function(){var T=new Uint8Array(p*x);return l(a,a.exports[h[v]],T,p,x,y,a.exports[c[S]]),T})}}})();function kf(i,e){if(e===E1)return console.warn("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Geometry already defined as triangles."),i;if(e===Ph||e===am){let t=i.getIndex();if(t===null){const a=[],r=i.getAttribute("position");if(r!==void 0){for(let o=0;o<r.count;o++)a.push(o);i.setIndex(a),t=i.getIndex()}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Undefined position attribute. Processing not possible."),i}const n=t.count-2,s=[];if(e===Ph)for(let a=1;a<=n;a++)s.push(t.getX(0)),s.push(t.getX(a)),s.push(t.getX(a+1));else for(let a=0;a<n;a++)a%2===0?(s.push(t.getX(a)),s.push(t.getX(a+1)),s.push(t.getX(a+2))):(s.push(t.getX(a+2)),s.push(t.getX(a+1)),s.push(t.getX(a)));return s.length/3!==n&&console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unable to generate correct amount of triangles."),i.setIndex(s),i.clearGroups(),i}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unknown draw mode:",e),i}function y2(i){const e=new Map,t=new Map,n=i.clone();return qm(i,n,function(s,a){e.set(a,s),t.set(s,a)}),n.traverse(function(s){if(!s.isSkinnedMesh)return;const a=s,r=e.get(s),o=r.skeleton.bones;a.skeleton=r.skeleton.clone(),a.bindMatrix.copy(r.bindMatrix),a.skeleton.bones=o.map(function(l){return t.get(l)}),a.bind(a.skeleton,a.bindMatrix)}),n}function qm(i,e,t){t(i,e);for(let n=0;n<i.children.length;n++)qm(i.children[n],e.children[n],t)}class Xm extends Bs{constructor(e){super(e),this.dracoLoader=null,this.ktx2Loader=null,this.meshoptDecoder=null,this.pluginCallbacks=[],this.register(function(t){return new E2(t)}),this.register(function(t){return new A2(t)}),this.register(function(t){return new R2(t)}),this.register(function(t){return new O2(t)}),this.register(function(t){return new k2(t)}),this.register(function(t){return new B2(t)}),this.register(function(t){return new P2(t)}),this.register(function(t){return new D2(t)}),this.register(function(t){return new L2(t)}),this.register(function(t){return new I2(t)}),this.register(function(t){return new T2(t)}),this.register(function(t){return new N2(t)}),this.register(function(t){return new C2(t)}),this.register(function(t){return new U2(t)}),this.register(function(t){return new F2(t)}),this.register(function(t){return new M2(t)}),this.register(function(t){return new Bf(t,nt.EXT_MESHOPT_COMPRESSION)}),this.register(function(t){return new Bf(t,nt.KHR_MESHOPT_COMPRESSION)}),this.register(function(t){return new z2(t)})}load(e,t,n,s){const a=this;let r;if(this.resourcePath!=="")r=this.resourcePath;else if(this.path!==""){const c=gr.extractUrlBase(e);r=gr.resolveURL(c,this.path)}else r=gr.extractUrlBase(e);this.manager.itemStart(e);const o=function(c){s?s(c):console.error(c),a.manager.itemError(e),a.manager.itemEnd(e)},l=new Td(this.manager);l.setPriority(this.priority),l.setCache(this.cache),l.setPath(this.path),l.setResponseType("arraybuffer"),l.setRequestHeader(this.requestHeader),l.setWithCredentials(this.withCredentials),l.load(e,function(c){try{a.parse(c,r,function(h){t(h),a.manager.itemEnd(e)},o)}catch(h){o(h)}},n,o)}setDRACOLoader(e){return this.dracoLoader=e,this}setKTX2Loader(e){return this.ktx2Loader=e,this}setMeshoptDecoder(e){return this.meshoptDecoder=e,this}register(e){return this.pluginCallbacks.indexOf(e)===-1&&this.pluginCallbacks.push(e),this}unregister(e){return this.pluginCallbacks.indexOf(e)!==-1&&this.pluginCallbacks.splice(this.pluginCallbacks.indexOf(e),1),this}parse(e,t,n,s){let a;const r={},o={},l=new TextDecoder;if(typeof e=="string")a=JSON.parse(e);else if(e instanceof ArrayBuffer)if(l.decode(new Uint8Array(e,0,4))===jm){try{r[nt.KHR_BINARY_GLTF]=new G2(e)}catch(d){s&&s(d);return}a=JSON.parse(r[nt.KHR_BINARY_GLTF].content)}else a=JSON.parse(l.decode(e));else a=e;if(a.asset===void 0||a.asset.version[0]<2){s&&s(new Error("THREE.GLTFLoader: Unsupported asset. glTF versions >=2.0 are supported."));return}const c=new eM(a,{path:t||this.resourcePath||"",crossOrigin:this.crossOrigin,priority:this.priority,cache:this.cache,withCredentials:this.withCredentials,requestHeader:this.requestHeader,manager:this.manager,ktx2Loader:this.ktx2Loader,meshoptDecoder:this.meshoptDecoder});c.fileLoader.setRequestHeader(this.requestHeader);for(let h=0;h<this.pluginCallbacks.length;h++){const d=this.pluginCallbacks[h](c);d.name||console.error("THREE.GLTFLoader: Invalid plugin found: missing name"),o[d.name]=d,r[d.name]=!0}if(a.extensionsUsed)for(let h=0;h<a.extensionsUsed.length;++h){const d=a.extensionsUsed[h],u=a.extensionsRequired||[];switch(d){case nt.KHR_MATERIALS_UNLIT:r[d]=new w2;break;case nt.KHR_DRACO_MESH_COMPRESSION:r[d]=new H2(a,this.dracoLoader);break;case nt.KHR_TEXTURE_TRANSFORM:r[d]=new V2;break;case nt.KHR_MESH_QUANTIZATION:r[d]=new W2;break;default:u.indexOf(d)>=0&&o[d]===void 0&&console.warn('THREE.GLTFLoader: Unknown extension "'+d+'".')}}c.setExtensions(r),c.setPlugins(o),c.parse(n,s)}parseAsync(e,t){const n=this;return new Promise(function(s,a){n.parse(e,t,s,a)})}}function S2(){let i={};return{get:function(e){return i[e]},add:function(e,t){i[e]=t},remove:function(e){delete i[e]},removeAll:function(){i={}}}}function Dt(i,e,t){const n=i.json.materials[e];return n.extensions&&n.extensions[t]?n.extensions[t]:null}const nt={KHR_BINARY_GLTF:"KHR_binary_glTF",KHR_DRACO_MESH_COMPRESSION:"KHR_draco_mesh_compression",KHR_LIGHTS_PUNCTUAL:"KHR_lights_punctual",KHR_MATERIALS_CLEARCOAT:"KHR_materials_clearcoat",KHR_MATERIALS_DIFFUSE_ROUGHNESS:"KHR_materials_diffuse_roughness",KHR_MATERIALS_DISPERSION:"KHR_materials_dispersion",KHR_MATERIALS_IOR:"KHR_materials_ior",KHR_MATERIALS_SHEEN:"KHR_materials_sheen",KHR_MATERIALS_SPECULAR:"KHR_materials_specular",KHR_MATERIALS_TRANSMISSION:"KHR_materials_transmission",KHR_MATERIALS_IRIDESCENCE:"KHR_materials_iridescence",KHR_MATERIALS_ANISOTROPY:"KHR_materials_anisotropy",KHR_MATERIALS_UNLIT:"KHR_materials_unlit",KHR_MATERIALS_VOLUME:"KHR_materials_volume",KHR_TEXTURE_BASISU:"KHR_texture_basisu",KHR_TEXTURE_TRANSFORM:"KHR_texture_transform",KHR_MESH_QUANTIZATION:"KHR_mesh_quantization",KHR_MATERIALS_EMISSIVE_STRENGTH:"KHR_materials_emissive_strength",EXT_MATERIALS_BUMP:"EXT_materials_bump",EXT_TEXTURE_WEBP:"EXT_texture_webp",EXT_TEXTURE_AVIF:"EXT_texture_avif",EXT_MESHOPT_COMPRESSION:"EXT_meshopt_compression",KHR_MESHOPT_COMPRESSION:"KHR_meshopt_compression",EXT_MESH_GPU_INSTANCING:"EXT_mesh_gpu_instancing"};class M2{constructor(e){this.parser=e,this.name=nt.KHR_LIGHTS_PUNCTUAL,this.cache={refs:{},uses:{}}}_markDefs(){const e=this.parser,t=this.parser.json.nodes||[];for(let n=0,s=t.length;n<s;n++){const a=t[n];a.extensions&&a.extensions[this.name]&&a.extensions[this.name].light!==void 0&&e._addNodeRef(this.cache,a.extensions[this.name].light)}}_loadLight(e){const t=this.parser,n="light:"+e;let s=t.cache.get(n);if(s)return s;const a=t.json,l=((a.extensions&&a.extensions[this.name]||{}).lights||[])[e];let c;const h=new Ie(16777215);l.color!==void 0&&h.setRGB(l.color[0],l.color[1],l.color[2],En);const d=l.range!==void 0?l.range:0;switch(l.type){case"directional":c=new Lh(h),c.target.position.set(0,0,-1),c.add(c.target);break;case"point":c=new Lm(h),c.distance=d;break;case"spot":c=new Ad(h),c.distance=d,l.spot=l.spot||{},l.spot.innerConeAngle=l.spot.innerConeAngle!==void 0?l.spot.innerConeAngle:0,l.spot.outerConeAngle=l.spot.outerConeAngle!==void 0?l.spot.outerConeAngle:Math.PI/4,c.angle=l.spot.outerConeAngle,c.penumbra=1-l.spot.innerConeAngle/l.spot.outerConeAngle,c.target.position.set(0,0,-1),c.add(c.target);break;default:throw new Error("THREE.GLTFLoader: Unexpected light type: "+l.type)}return c.position.set(0,0,0),ui(c,l),l.intensity!==void 0&&(c.intensity=l.intensity),c.name=t.createUniqueName(l.name||"light_"+e),s=Promise.resolve(c),t.cache.add(n,s),s}getDependency(e,t){if(e==="light")return this._loadLight(t)}createNodeAttachment(e){const t=this,n=this.parser,a=n.json.nodes[e],o=(a.extensions&&a.extensions[this.name]||{}).light;return o===void 0?null:this._loadLight(o).then(function(l){return n._getNodeRef(t.cache,o,l)})}}class w2{constructor(){this.name=nt.KHR_MATERIALS_UNLIT}getMaterialType(){return Kn}extendParams(e,t,n){const s=[];e.color=new Ie(1,1,1),e.opacity=1;const a=t.pbrMetallicRoughness;if(a){if(Array.isArray(a.baseColorFactor)){const r=a.baseColorFactor;e.color.setRGB(r[0],r[1],r[2],En),e.opacity=r[3]}a.baseColorTexture!==void 0&&s.push(n.assignTexture(e,"map",a.baseColorTexture,Lt))}return Promise.all(s)}}class T2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_EMISSIVE_STRENGTH}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);return n===null||n.emissiveStrength!==void 0&&(t.emissiveIntensity=n.emissiveStrength),Promise.resolve()}}class E2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_CLEARCOAT}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(n.clearcoatFactor!==void 0&&(t.clearcoat=n.clearcoatFactor),n.clearcoatTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatMap",n.clearcoatTexture)),n.clearcoatRoughnessFactor!==void 0&&(t.clearcoatRoughness=n.clearcoatRoughnessFactor),n.clearcoatRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatRoughnessMap",n.clearcoatRoughnessTexture)),n.clearcoatNormalTexture!==void 0&&(s.push(this.parser.assignTexture(t,"clearcoatNormalMap",n.clearcoatNormalTexture)),n.clearcoatNormalTexture.scale!==void 0)){const a=n.clearcoatNormalTexture.scale;t.clearcoatNormalScale=new Ee(a,a)}return Promise.all(s)}}class A2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_DIFFUSE_ROUGHNESS}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.diffuseRoughness=n.diffuseRoughnessFactor!==void 0?n.diffuseRoughnessFactor:0,n.diffuseRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"diffuseRoughnessMap",n.diffuseRoughnessTexture)),Promise.all(s)}}class R2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_DISPERSION}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);return n===null||(t.dispersion=n.dispersion!==void 0?n.dispersion:0),Promise.resolve()}}class C2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_IRIDESCENCE}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.iridescenceFactor!==void 0&&(t.iridescence=n.iridescenceFactor),n.iridescenceTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceMap",n.iridescenceTexture)),n.iridescenceIor!==void 0&&(t.iridescenceIOR=n.iridescenceIor),n.iridescenceThicknessMinimum!==void 0&&(t.iridescenceThicknessMinimum=n.iridescenceThicknessMinimum),n.iridescenceThicknessMaximum!==void 0&&(t.iridescenceThicknessMaximum=n.iridescenceThicknessMaximum),n.iridescenceThicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceThicknessMap",n.iridescenceThicknessTexture)),Promise.all(s)}}class P2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_SHEEN}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(t.sheenColor=new Ie(0,0,0),t.sheenRoughness=0,t.sheen=1,n.sheenColorFactor!==void 0){const a=n.sheenColorFactor;t.sheenColor.setRGB(a[0],a[1],a[2],En)}return n.sheenRoughnessFactor!==void 0&&(t.sheenRoughness=n.sheenRoughnessFactor),n.sheenColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenColorMap",n.sheenColorTexture,Lt)),n.sheenRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenRoughnessMap",n.sheenRoughnessTexture)),Promise.all(s)}}class D2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_TRANSMISSION}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.transmissionFactor!==void 0&&(t.transmission=n.transmissionFactor),n.transmissionTexture!==void 0&&s.push(this.parser.assignTexture(t,"transmissionMap",n.transmissionTexture)),Promise.all(s)}}class L2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_VOLUME}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.thickness=n.thicknessFactor!==void 0?n.thicknessFactor:0,n.thicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"thicknessMap",n.thicknessTexture)),t.attenuationDistance=n.attenuationDistance||1/0;const a=n.attenuationColor||[1,1,1];return t.attenuationColor=new Ie().setRGB(a[0],a[1],a[2],En),Promise.all(s)}}class I2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_IOR}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);return n===null||(t.ior=n.ior!==void 0?n.ior:1.5,t.ior===0&&(t.ior=1e3)),Promise.resolve()}}class N2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_SPECULAR}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.specularIntensity=n.specularFactor!==void 0?n.specularFactor:1,n.specularTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularIntensityMap",n.specularTexture));const a=n.specularColorFactor||[1,1,1];return t.specularColor=new Ie().setRGB(a[0],a[1],a[2],En),n.specularColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularColorMap",n.specularColorTexture,Lt)),Promise.all(s)}}class F2{constructor(e){this.parser=e,this.name=nt.EXT_MATERIALS_BUMP}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.bumpScale=n.bumpFactor!==void 0?n.bumpFactor:1,n.bumpTexture!==void 0&&s.push(this.parser.assignTexture(t,"bumpMap",n.bumpTexture)),Promise.all(s)}}class U2{constructor(e){this.parser=e,this.name=nt.KHR_MATERIALS_ANISOTROPY}getMaterialType(e){return Dt(this.parser,e,this.name)!==null?vn:null}extendMaterialParams(e,t){const n=Dt(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.anisotropyStrength!==void 0&&(t.anisotropy=n.anisotropyStrength),n.anisotropyRotation!==void 0&&(t.anisotropyRotation=n.anisotropyRotation),n.anisotropyTexture!==void 0&&s.push(this.parser.assignTexture(t,"anisotropyMap",n.anisotropyTexture)),Promise.all(s)}}class O2{constructor(e){this.parser=e,this.name=nt.KHR_TEXTURE_BASISU}loadTexture(e){const t=this.parser,n=t.json,s=n.textures[e];if(!s.extensions||!s.extensions[this.name])return null;const a=s.extensions[this.name],r=t.options.ktx2Loader;if(!r){if(n.extensionsRequired&&n.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setKTX2Loader must be called before loading KTX2 textures");return null}return t.loadTextureImage(e,a.source,r)}}class k2{constructor(e){this.parser=e,this.name=nt.EXT_TEXTURE_WEBP}loadTexture(e){const t=this.name,n=this.parser,s=n.json,a=s.textures[e];if(!a.extensions||!a.extensions[t])return null;const r=a.extensions[t],o=s.images[r.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,r.source,l)}}class B2{constructor(e){this.parser=e,this.name=nt.EXT_TEXTURE_AVIF}loadTexture(e){const t=this.name,n=this.parser,s=n.json,a=s.textures[e];if(!a.extensions||!a.extensions[t])return null;const r=a.extensions[t],o=s.images[r.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,r.source,l)}}class Bf{constructor(e,t){this.name=t,this.parser=e}loadBufferView(e){const t=this.parser.json,n=t.bufferViews[e];if(n.extensions&&n.extensions[this.name]){const s=n.extensions[this.name],a=this.parser.getDependency("buffer",s.buffer),r=this.parser.options.meshoptDecoder;if(!r||!r.supported){if(t.extensionsRequired&&t.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setMeshoptDecoder must be called before loading compressed files");return null}return a.then(function(o){const l=s.byteOffset||0,c=s.byteLength||0,h=s.count,d=s.byteStride,u=new Uint8Array(o,l,c);return r.decodeGltfBufferAsync?r.decodeGltfBufferAsync(h,d,u,s.mode,s.filter).then(function(f){return f.buffer}):r.ready.then(function(){const f=new ArrayBuffer(h*d);return r.decodeGltfBuffer(new Uint8Array(f),h,d,u,s.mode,s.filter),f})})}else return null}}class z2{constructor(e){this.name=nt.EXT_MESH_GPU_INSTANCING,this.parser=e}createNodeMesh(e){const t=this.parser.json,n=t.nodes[e];if(!n.extensions||!n.extensions[this.name]||n.mesh===void 0)return null;const s=t.meshes[n.mesh];for(const c of s.primitives)if(c.mode!==Gn.TRIANGLES&&c.mode!==Gn.TRIANGLE_STRIP&&c.mode!==Gn.TRIANGLE_FAN&&c.mode!==void 0)return null;const r=n.extensions[this.name].attributes,o=[],l={};for(const c in r)o.push(this.parser.getDependency("accessor",r[c]).then(h=>(l[c]=h,l[c])));return o.length<1?null:(o.push(this.parser.createNodeMesh(e)),Promise.all(o).then(c=>{const h=c.pop(),d=h.isGroup?h.children:[h],u=c[0].count,f=[];for(const g of d){const b=new Xe,m=new N,p=new Zn,x=new N(1,1,1),y=new Cb(g.geometry,g.material,u);for(let S=0;S<u;S++)l.TRANSLATION&&m.fromBufferAttribute(l.TRANSLATION,S),l.ROTATION&&p.fromBufferAttribute(l.ROTATION,S),l.SCALE&&x.fromBufferAttribute(l.SCALE,S),y.setMatrixAt(S,b.compose(m,p,x));let v=null;for(const S in l)if(S==="_COLOR_0"){const T=l[S];y.instanceColor=new rl(T.array,T.itemSize,T.normalized)}else if(S!=="TRANSLATION"&&S!=="ROTATION"&&S!=="SCALE"){if(v===null){const _=y.geometry;v=new Yt,v.name=_.name;for(const M in _.attributes)v.setAttribute(M,_.attributes[M]);for(const M in _.morphAttributes)v.morphAttributes[M]=_.morphAttributes[M];_.index!==null&&v.setIndex(_.index),v.morphTargetsRelative=_.morphTargetsRelative;for(const M of _.groups)v.addGroup(M.start,M.count,M.materialIndex);_.boundingBox!==null&&(v.boundingBox=_.boundingBox.clone()),_.boundingSphere!==null&&(v.boundingSphere=_.boundingSphere.clone()),v.drawRange.start=_.drawRange.start,v.drawRange.count=_.drawRange.count,v.userData=Object.assign({},_.userData),y.geometry=v}const T=l[S];v.setAttribute(S,new rl(T.array,T.itemSize,T.normalized))}St.prototype.copy.call(y,g),this.parser.assignFinalMaterial(y),f.push(y)}return h.isGroup?(h.clear(),h.add(...f),h):f[0]}))}}const jm="glTF",Ya=12,zf={JSON:1313821514,BIN:5130562};class G2{constructor(e){this.name=nt.KHR_BINARY_GLTF,this.content=null,this.body=null;const t=new DataView(e,0,Ya),n=new TextDecoder;if(this.header={magic:n.decode(new Uint8Array(e.slice(0,4))),version:t.getUint32(4,!0),length:t.getUint32(8,!0)},this.header.magic!==jm)throw new Error("THREE.GLTFLoader: Unsupported glTF-Binary header.");if(this.header.version<2)throw new Error("THREE.GLTFLoader: Legacy binary file detected.");const s=this.header.length-Ya,a=new DataView(e,Ya);let r=0;for(;r<s;){const o=a.getUint32(r,!0);r+=4;const l=a.getUint32(r,!0);if(r+=4,l===zf.JSON){const c=new Uint8Array(e,Ya+r,o);this.content=n.decode(c)}else if(l===zf.BIN){const c=Ya+r;this.body=e.slice(c,c+o)}r+=o}if(this.content===null)throw new Error("THREE.GLTFLoader: JSON content not found.")}}class H2{constructor(e,t){if(!t)throw new Error("THREE.GLTFLoader: No DRACOLoader instance provided.");this.name=nt.KHR_DRACO_MESH_COMPRESSION,this.json=e,this.dracoLoader=t,this.dracoLoader.preload()}decodePrimitive(e,t){const n=this.json,s=this.dracoLoader,a=e.extensions[this.name].bufferView,r=e.extensions[this.name].attributes,o={},l={},c={};for(const h in r){const d=Uh[h]||h.toLowerCase();o[d]=r[h]}for(const h in e.attributes){const d=Uh[h]||h.toLowerCase();if(r[h]!==void 0){const u=n.accessors[e.attributes[h]],f=ba[u.componentType];c[d]=f.name,l[d]=u.normalized===!0}}return t.getDependency("bufferView",a).then(function(h){return new Promise(function(d,u){s.decodeDracoFile(h,function(f){for(const g in f.attributes){const b=f.attributes[g],m=l[g];m!==void 0&&(b.normalized=m)}d(f)},o,c,En,u)})})}}class V2{constructor(){this.name=nt.KHR_TEXTURE_TRANSFORM}extendTexture(e,t){if((t.texCoord===void 0||t.texCoord===e.channel)&&t.offset===void 0&&t.rotation===void 0&&t.scale===void 0)return e;if(e=e.clone(),t.texCoord!==void 0&&(e.channel=t.texCoord),t.offset!==void 0&&e.offset.fromArray(t.offset),t.rotation!==void 0&&(e.rotation=t.rotation),t.scale!==void 0&&e.repeat.fromArray(t.scale),t.rotation!==void 0){const n=Math.cos(e.rotation),s=Math.sin(e.rotation);e.matrix.set(e.repeat.x*n,e.repeat.y*s,e.offset.x,-e.repeat.x*s,e.repeat.y*n,e.offset.y,0,0,1),e.matrixAutoUpdate=!1}return e.needsUpdate=!0,e}}class W2{constructor(){this.name=nt.KHR_MESH_QUANTIZATION}}class Km extends Da{constructor(e,t,n,s){super(e,t,n,s)}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,a=e*s*3+s;for(let r=0;r!==s;r++)t[r]=n[a+r];return t}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=o*2,c=o*3,h=s-t,d=(n-t)/h,u=d*d,f=u*d,g=e*c,b=g-c,m=-2*f+3*u,p=f-u,x=1-m,y=p-u+d;for(let v=0;v!==o;v++){const S=r[b+v+o],T=r[b+v+l]*h,_=r[g+v+o],M=r[g+v]*h;a[v]=x*S+y*T+m*_+p*M}return a}}const q2=new Zn;class X2 extends Km{interpolate_(e,t,n,s){const a=super.interpolate_(e,t,n,s);return q2.fromArray(a).normalize().toArray(a),a}}const Gn={POINTS:0,LINES:1,LINE_LOOP:2,LINE_STRIP:3,TRIANGLES:4,TRIANGLE_STRIP:5,TRIANGLE_FAN:6},ba={5120:Int8Array,5121:Uint8Array,5122:Int16Array,5123:Uint16Array,5125:Uint32Array,5126:Float32Array},Gf={9728:Ft,9729:Nt,9984:Zp,9985:zo,9986:sr,9987:si},Hf={33071:Un,33648:wr,10497:Jn},bc={SCALAR:1,VEC2:2,VEC3:3,VEC4:4,MAT2:4,MAT3:9,MAT4:16},Uh={POSITION:"position",NORMAL:"normal",TANGENT:"tangent",TEXCOORD_0:"uv",TEXCOORD_1:"uv1",TEXCOORD_2:"uv2",TEXCOORD_3:"uv3",COLOR_0:"color",WEIGHTS_0:"skinWeight",JOINTS_0:"skinIndex"},es={scale:"scale",translation:"position",rotation:"quaternion",weights:"morphTargetInfluences"},j2={CUBICSPLINE:void 0,LINEAR:Ar,STEP:Er},_c={OPAQUE:"OPAQUE",MASK:"MASK",BLEND:"BLEND"};function K2(i){return i.DefaultMaterial===void 0&&(i.DefaultMaterial=new un({color:16777215,emissive:0,metalness:1,roughness:1,transparent:!1,depthTest:!0,side:ls})),i.DefaultMaterial}function ys(i,e,t){for(const n in t.extensions)i[n]===void 0&&(e.userData.gltfExtensions=e.userData.gltfExtensions||{},e.userData.gltfExtensions[n]=t.extensions[n])}function ui(i,e){e.extras!==void 0&&(typeof e.extras=="object"?Object.assign(i.userData,e.extras):console.warn("THREE.GLTFLoader: Ignoring primitive type .extras, "+e.extras))}function $2(i,e,t){let n=!1,s=!1,a=!1;for(let c=0,h=e.length;c<h;c++){const d=e[c];if(d.POSITION!==void 0&&(n=!0),d.NORMAL!==void 0&&(s=!0),d.COLOR_0!==void 0&&(a=!0),n&&s&&a)break}if(!n&&!s&&!a)return Promise.resolve(i);const r=[],o=[],l=[];for(let c=0,h=e.length;c<h;c++){const d=e[c];if(n){const u=d.POSITION!==void 0?t.getDependency("accessor",d.POSITION):i.attributes.position;r.push(u)}if(s){const u=d.NORMAL!==void 0?t.getDependency("accessor",d.NORMAL):i.attributes.normal;o.push(u)}if(a){const u=d.COLOR_0!==void 0?t.getDependency("accessor",d.COLOR_0):i.attributes.color;l.push(u)}}return Promise.all([Promise.all(r),Promise.all(o),Promise.all(l)]).then(function(c){const h=c[0],d=c[1],u=c[2];return n&&(i.morphAttributes.position=h),s&&(i.morphAttributes.normal=d),a&&(i.morphAttributes.color=u),i.morphTargetsRelative=!0,i})}function Y2(i,e){if(i.updateMorphTargets(),e.weights!==void 0)for(let t=0,n=e.weights.length;t<n;t++)i.morphTargetInfluences[t]=e.weights[t];if(e.extras&&Array.isArray(e.extras.targetNames)){const t=e.extras.targetNames;if(i.morphTargetInfluences.length===t.length){i.morphTargetDictionary={};for(let n=0,s=t.length;n<s;n++)i.morphTargetDictionary[t[n]]=n}else console.warn("THREE.GLTFLoader: Invalid extras.targetNames length. Ignoring names.")}}function J2(i){let e;const t=i.extensions&&i.extensions[nt.KHR_DRACO_MESH_COMPRESSION];if(t?e="draco:"+t.bufferView+":"+t.indices+":"+vc(t.attributes):e=i.indices+":"+vc(i.attributes)+":"+i.mode,i.targets!==void 0)for(let n=0,s=i.targets.length;n<s;n++)e+=":"+vc(i.targets[n]);return e}function vc(i){let e="";const t=Object.keys(i).sort();for(let n=0,s=t.length;n<s;n++)e+=t[n]+":"+i[t[n]]+";";return e}function Oh(i){switch(i){case Int8Array:return 1/127;case Uint8Array:return 1/255;case Int16Array:return 1/32767;case Uint16Array:return 1/65535;default:throw new Error("THREE.GLTFLoader: Unsupported normalized accessor component type.")}}function Z2(i){return i.search(/\.jpe?g($|\?)/i)>0||i.search(/^data\:image\/jpeg/)===0?"image/jpeg":i.search(/\.webp($|\?)/i)>0||i.search(/^data\:image\/webp/)===0?"image/webp":i.search(/\.ktx2($|\?)/i)>0||i.search(/^data\:image\/ktx2/)===0?"image/ktx2":"image/png"}const Q2=new Xe;class eM{constructor(e={},t={}){this.json=e,this.extensions={},this.plugins={},this.options=t,this.cache=new S2,this.associations=new Map,this.primitiveCache={},this.nodeCache={},this.meshCache={refs:{},uses:{}},this.cameraCache={refs:{},uses:{}},this.lightCache={refs:{},uses:{}},this.sourceCache={},this.textureCache={},this.nodeNamesUsed={};let n=!1,s=-1,a=!1,r=-1;if(typeof navigator<"u"&&typeof navigator.userAgent<"u"){const o=navigator.userAgent;n=/^((?!chrome|android).)*safari/i.test(o)===!0;const l=o.match(/Version\/(\d+)/);s=n&&l?parseInt(l[1],10):-1,a=o.indexOf("Firefox")>-1,r=a?o.match(/Firefox\/([0-9]+)\./)[1]:-1}typeof createImageBitmap>"u"||n&&s<17||a&&r<98?(this.textureLoader=new i_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)):(this.textureLoader=new o_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)),this.textureLoader.setCrossOrigin(this.options.crossOrigin),this.textureLoader.setWithCredentials(this.options.withCredentials),this.textureLoader.setRequestHeader(this.options.requestHeader),this.fileLoader=new Td(this.options.manager),this.fileLoader.setPriority(this.options.priority),this.fileLoader.setCache(this.options.cache),this.fileLoader.setResponseType("arraybuffer"),(this.options.withCredentials||this.options.crossOrigin==="use-credentials")&&this.fileLoader.setWithCredentials(!0)}setExtensions(e){this.extensions=e}setPlugins(e){this.plugins=e}parse(e,t){const n=this,s=this.json,a=this.extensions;this.cache.removeAll(),this.nodeCache={},this._invokeAll(function(r){return r._markDefs&&r._markDefs()}),Promise.all(this._invokeAll(function(r){return r.beforeRoot&&r.beforeRoot()})).then(function(){return Promise.all([n.getDependencies("scene"),n.getDependencies("animation"),n.getDependencies("camera")])}).then(function(r){const o={scene:r[0][s.scene||0],scenes:r[0],animations:r[1],cameras:r[2],asset:s.asset,parser:n,userData:{}};return ys(a,o,s),ui(o,s),Promise.all(n._invokeAll(function(l){return l.afterRoot&&l.afterRoot(o)})).then(function(){for(const l of o.scenes)l.updateMatrixWorld();e(o)})}).catch(t)}_markDefs(){const e=this.json.nodes||[],t=this.json.skins||[],n=this.json.meshes||[];for(let s=0,a=t.length;s<a;s++){const r=t[s].joints;for(let o=0,l=r.length;o<l;o++)e[r[o]].isBone=!0}for(let s=0,a=e.length;s<a;s++){const r=e[s];r.mesh!==void 0&&(this._addNodeRef(this.meshCache,r.mesh),r.skin!==void 0&&(n[r.mesh].isSkinnedMesh=!0)),r.camera!==void 0&&this._addNodeRef(this.cameraCache,r.camera)}}_addNodeRef(e,t){t!==void 0&&(e.refs[t]===void 0&&(e.refs[t]=e.uses[t]=0),e.refs[t]++)}_getNodeRef(e,t,n){if(e.refs[t]<=1)return n;const s=n.clone(),a=(r,o)=>{const l=this.associations.get(r);l!=null&&this.associations.set(o,l);for(const[c,h]of r.children.entries())a(h,o.children[c])};return a(n,s),s.name+="_instance_"+e.uses[t]++,s}_invokeOne(e){const t=Object.values(this.plugins);t.push(this);for(let n=0;n<t.length;n++){const s=e(t[n]);if(s)return s}return null}_invokeAll(e){const t=Object.values(this.plugins);t.unshift(this);const n=[];for(let s=0;s<t.length;s++){const a=e(t[s]);a&&n.push(a)}return n}getDependency(e,t){const n=e+":"+t;let s=this.cache.get(n);if(!s){switch(e){case"scene":s=this.loadScene(t);break;case"node":s=this._invokeOne(function(a){return a.loadNode&&a.loadNode(t)});break;case"mesh":s=this._invokeOne(function(a){return a.loadMesh&&a.loadMesh(t)});break;case"accessor":s=this.loadAccessor(t);break;case"bufferView":s=this._invokeOne(function(a){return a.loadBufferView&&a.loadBufferView(t)});break;case"buffer":s=this.loadBuffer(t);break;case"material":s=this._invokeOne(function(a){return a.loadMaterial&&a.loadMaterial(t)});break;case"texture":s=this._invokeOne(function(a){return a.loadTexture&&a.loadTexture(t)});break;case"skin":s=this.loadSkin(t);break;case"animation":s=this._invokeOne(function(a){return a.loadAnimation&&a.loadAnimation(t)});break;case"camera":s=this.loadCamera(t);break;default:if(s=this._invokeOne(function(a){return a!=this&&a.getDependency&&a.getDependency(e,t)}),!s)throw new Error("Unknown type: "+e);break}this.cache.add(n,s)}return s}getDependencies(e){let t=this.cache.get(e);if(!t){const n=this,s=this.json[e+(e==="mesh"?"es":"s")]||[];t=Promise.all(s.map(function(a,r){return n.getDependency(e,r)})),this.cache.add(e,t)}return t}loadBuffer(e){const t=this.json.buffers[e],n=this.fileLoader;if(t.type&&t.type!=="arraybuffer")throw new Error("THREE.GLTFLoader: "+t.type+" buffer type is not supported.");if(t.uri===void 0&&e===0)return Promise.resolve(this.extensions[nt.KHR_BINARY_GLTF].body);const s=this.options;return new Promise(function(a,r){n.load(gr.resolveURL(t.uri,s.path),a,void 0,function(){r(new Error('THREE.GLTFLoader: Failed to load buffer "'+t.uri+'".'))})})}loadBufferView(e){const t=this.json.bufferViews[e];return this.getDependency("buffer",t.buffer).then(function(n){const s=t.byteLength||0,a=t.byteOffset||0;return n.slice(a,a+s)})}loadAccessor(e){const t=this,n=this.json,s=this.json.accessors[e];if(s.bufferView===void 0&&s.sparse===void 0){const r=bc[s.type],o=ba[s.componentType],l=s.normalized===!0,c=new o(s.count*r);return Promise.resolve(new Tn(c,r,l))}const a=[];return s.bufferView!==void 0?a.push(this.getDependency("bufferView",s.bufferView)):a.push(null),s.sparse!==void 0&&(a.push(this.getDependency("bufferView",s.sparse.indices.bufferView)),a.push(this.getDependency("bufferView",s.sparse.values.bufferView))),Promise.all(a).then(function(r){const o=r[0],l=bc[s.type],c=ba[s.componentType],h=c.BYTES_PER_ELEMENT,d=h*l,u=s.byteOffset||0,f=s.bufferView!==void 0?n.bufferViews[s.bufferView].byteStride:void 0,g=s.normalized===!0;let b,m;if(f&&f!==d){const p=Math.floor(u/f),x="InterleavedBuffer:"+s.bufferView+":"+s.componentType+":"+p+":"+s.count;let y=t.cache.get(x);y||(b=new c(o,p*f,s.count*f/h),y=new gm(b,f/h),t.cache.add(x,y)),m=new Dr(y,l,u%f/h,g)}else o===null?b=new c(s.count*l):b=new c(o,u,s.count*l),m=new Tn(b,l,g);if(s.sparse!==void 0){const p=bc.SCALAR,x=ba[s.sparse.indices.componentType],y=s.sparse.indices.byteOffset||0,v=s.sparse.values.byteOffset||0,S=new x(r[1],y,s.sparse.count*p),T=new c(r[2],v,s.sparse.count*l);o!==null&&(m=new Tn(m.array.slice(),m.itemSize,m.normalized)),m.normalized=!1;for(let _=0,M=S.length;_<M;_++){const D=S[_];if(m.setX(D,T[_*l]),l>=2&&m.setY(D,T[_*l+1]),l>=3&&m.setZ(D,T[_*l+2]),l>=4&&m.setW(D,T[_*l+3]),l>=5)throw new Error("THREE.GLTFLoader: Unsupported itemSize in sparse BufferAttribute.")}m.normalized=g}return m})}loadTexture(e){const t=this.json,n=this.options,a=t.textures[e].source,r=t.images[a];let o=this.textureLoader;if(r.uri){const l=n.manager.getHandler(r.uri);l!==null&&(o=l)}return this.loadTextureImage(e,a,o)}loadTextureImage(e,t,n){const s=this,a=this.json,r=a.textures[e],o=a.images[t],l=(o.uri||o.bufferView)+":"+r.sampler;if(this.textureCache[l])return this.textureCache[l];const c=this.loadImageSource(t,n).then(function(h){h.flipY=!1,h.name=r.name||o.name||"",h.name===""&&typeof o.uri=="string"&&o.uri.startsWith("data:image/")===!1&&(h.name=o.uri);const u=(a.samplers||{})[r.sampler]||{};return h.magFilter=Gf[u.magFilter]||Nt,h.minFilter=Gf[u.minFilter]||si,h.wrapS=Hf[u.wrapS]||Jn,h.wrapT=Hf[u.wrapT]||Jn,h.generateMipmaps=!h.isCompressedTexture&&h.minFilter!==Ft&&h.minFilter!==Nt,s.associations.set(h,{textures:e}),h}).catch(function(){return null});return this.textureCache[l]=c,c}loadImageSource(e,t){const n=this,s=this.json,a=this.options;if(this.sourceCache[e]!==void 0)return this.sourceCache[e].then(u=>u.clone());const r=s.images[e],o=self.URL||self.webkitURL;let l=r.uri||"",c=!1,h;if(t.isKTX2Loader===!0&&r.bufferView!==void 0)h=n.getDependency("bufferView",r.bufferView).then(function(u){return new Promise(function(f,g){t.parse(u,f,g)})});else{if(r.bufferView!==void 0)l=n.getDependency("bufferView",r.bufferView).then(function(u){c=!0;const f=new Blob([u],{type:r.mimeType});return l=o.createObjectURL(f),l});else if(r.uri===void 0)throw new Error("THREE.GLTFLoader: Image "+e+" is missing URI and bufferView");h=Promise.resolve(l).then(function(u){return new Promise(function(f,g){let b=f;t.isImageBitmapLoader===!0&&(b=function(m){const p=new Bt(m);p.needsUpdate=!0,f(p)}),t.load(gr.resolveURL(u,a.path),b,void 0,g)})})}const d=h.then(function(u){return c===!0&&o.revokeObjectURL(l),ui(u,r),u.userData.mimeType=r.mimeType||Z2(r.uri),u}).catch(function(u){throw console.error("THREE.GLTFLoader: Couldn't load texture",l),u});return this.sourceCache[e]=d,d}assignTexture(e,t,n,s){const a=this;return this.getDependency("texture",n.index).then(function(r){if(!r)return null;if(n.texCoord!==void 0&&n.texCoord>0&&(r=r.clone(),r.channel=n.texCoord),a.extensions[nt.KHR_TEXTURE_TRANSFORM]){const o=n.extensions!==void 0?n.extensions[nt.KHR_TEXTURE_TRANSFORM]:void 0;if(o){const l=a.associations.get(r);r=a.extensions[nt.KHR_TEXTURE_TRANSFORM].extendTexture(r,o),a.associations.set(r,l)}}return s!==void 0&&(r.colorSpace=s),e[t]=r,r})}assignFinalMaterial(e){const t=e.geometry;let n=e.material;const s=t.attributes.tangent===void 0,a=t.attributes.color!==void 0,r=t.attributes.normal===void 0;if(e.isPoints){const o="PointsMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new ym,$n.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,l.sizeAttenuation=!1,this.cache.add(o,l)),n=l}else if(e.isLine){const o="LineBasicMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new xm,$n.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,this.cache.add(o,l)),n=l}if(s||a||r){let o="ClonedMaterial:"+n.uuid+":";s&&(o+="derivative-tangents:"),a&&(o+="vertex-colors:"),r&&(o+="flat-shading:");let l=this.cache.get(o);l||(l=n.clone(),a&&(l.vertexColors=!0),r&&(l.flatShading=!0),s&&(l.normalScale&&(l.normalScale.y*=-1),l.clearcoatNormalScale&&(l.clearcoatNormalScale.y*=-1)),this.cache.add(o,l),this.associations.set(l,this.associations.get(n))),n=l}e.material=n}getMaterialType(){return un}loadMaterial(e){const t=this,n=this.json,s=this.extensions,a=n.materials[e];let r;const o={},l=a.extensions||{},c=[];if(l[nt.KHR_MATERIALS_UNLIT]){const d=s[nt.KHR_MATERIALS_UNLIT];r=d.getMaterialType(),c.push(d.extendParams(o,a,t))}else{const d=a.pbrMetallicRoughness||{};if(o.color=new Ie(1,1,1),o.opacity=1,Array.isArray(d.baseColorFactor)){const u=d.baseColorFactor;o.color.setRGB(u[0],u[1],u[2],En),o.opacity=u[3]}d.baseColorTexture!==void 0&&c.push(t.assignTexture(o,"map",d.baseColorTexture,Lt)),o.metalness=d.metallicFactor!==void 0?d.metallicFactor:1,o.roughness=d.roughnessFactor!==void 0?d.roughnessFactor:1,d.metallicRoughnessTexture!==void 0&&(c.push(t.assignTexture(o,"metalnessMap",d.metallicRoughnessTexture)),c.push(t.assignTexture(o,"roughnessMap",d.metallicRoughnessTexture))),r=this._invokeOne(function(u){return u.getMaterialType&&u.getMaterialType(e)}),c.push(Promise.all(this._invokeAll(function(u){return u.extendMaterialParams&&u.extendMaterialParams(e,o)})))}a.doubleSided===!0&&(o.side=Nn);const h=a.alphaMode||_c.OPAQUE;if(h===_c.BLEND?(o.transparent=!0,o.depthWrite=!1):(o.transparent=!1,h===_c.MASK&&(o.alphaTest=a.alphaCutoff!==void 0?a.alphaCutoff:.5)),a.normalTexture!==void 0&&r!==Kn&&(c.push(t.assignTexture(o,"normalMap",a.normalTexture)),o.normalScale=new Ee(1,1),a.normalTexture.scale!==void 0)){const d=a.normalTexture.scale;o.normalScale.set(d,d)}if(a.occlusionTexture!==void 0&&r!==Kn&&(c.push(t.assignTexture(o,"aoMap",a.occlusionTexture)),a.occlusionTexture.strength!==void 0&&(o.aoMapIntensity=a.occlusionTexture.strength)),a.emissiveFactor!==void 0&&r!==Kn){const d=a.emissiveFactor;o.emissive=new Ie().setRGB(d[0],d[1],d[2],En)}return a.emissiveTexture!==void 0&&r!==Kn&&c.push(t.assignTexture(o,"emissiveMap",a.emissiveTexture,Lt)),Promise.all(c).then(function(){const d=new r(o);return a.name&&(d.name=a.name),ui(d,a),t.associations.set(d,{materials:e}),a.extensions&&ys(s,d,a),d})}createUniqueName(e){const t=vt.sanitizeNodeName(e||"");return t in this.nodeNamesUsed?t+"_"+ ++this.nodeNamesUsed[t]:(this.nodeNamesUsed[t]=0,t)}loadGeometries(e){const t=this,n=this.extensions,s=this.primitiveCache;function a(o){return n[nt.KHR_DRACO_MESH_COMPRESSION].decodePrimitive(o,t).then(function(l){return Vf(l,o,t)})}const r=[];for(let o=0,l=e.length;o<l;o++){const c=e[o],h=J2(c),d=s[h];if(d)r.push(d.promise);else{let u;c.extensions&&c.extensions[nt.KHR_DRACO_MESH_COMPRESSION]?u=a(c):u=Vf(new Yt,c,t),c.mode===Gn.TRIANGLE_STRIP?u=u.then(f=>kf(f,am)):c.mode===Gn.TRIANGLE_FAN&&(u=u.then(f=>kf(f,Ph))),s[h]={primitive:c,promise:u},r.push(u)}}return Promise.all(r)}loadMesh(e){const t=this,n=this.json,s=this.extensions,a=n.meshes[e],r=a.primitives,o=[];for(let l=0,c=r.length;l<c;l++){const h=r[l].material===void 0?K2(this.cache):this.getDependency("material",r[l].material);o.push(h)}return o.push(t.loadGeometries(r)),Promise.all(o).then(async function(l){const c=l.slice(0,l.length-1),h=l[l.length-1],d=[];for(let f=0,g=h.length;f<g;f++){const b=h[f],m=r[f];let p;const x=c[f];if(m.mode===Gn.TRIANGLES||m.mode===Gn.TRIANGLE_STRIP||m.mode===Gn.TRIANGLE_FAN||m.mode===void 0){const y=a.isSkinnedMesh===!0,v=b.hasAttribute("skinIndex")&&b.hasAttribute("skinWeight");y&&v===!1&&console.warn("THREE.GLTFLoader: Missing skinIndex or skinWeight attributes. Skinning disabled."),p=y&&v?new Es(b,x):new it(b,x),p.isSkinnedMesh===!0&&p.normalizeSkinWeights()}else if(m.mode===Gn.LINES)p=new Db(b,x);else if(m.mode===Gn.LINE_STRIP)p=new Sd(b,x);else if(m.mode===Gn.LINE_LOOP)p=new Lb(b,x);else if(m.mode===Gn.POINTS)p=new Sm(b,x);else throw new Error("THREE.GLTFLoader: Primitive mode unsupported: "+m.mode);Object.keys(p.geometry.morphAttributes).length>0&&Y2(p,a),p.name=t.createUniqueName(a.name||"mesh_"+e),ui(p,a),m.extensions&&ys(s,p,m),t.assignFinalMaterial(p),d.push(p)}for(let f=0,g=d.length;f<g;f++)t.associations.set(d[f],{meshes:e,primitives:f});if(d.length===1)return a.extensions&&ys(s,d[0],a),d[0];const u=new jn;a.extensions&&ys(s,u,a),t.associations.set(u,{meshes:e});for(let f=0,g=d.length;f<g;f++)u.add(d[f]);return u})}loadCamera(e){let t;const n=this.json.cameras[e],s=n[n.type];if(!s){console.warn("THREE.GLTFLoader: Missing camera parameters.");return}return n.type==="perspective"?t=new Sn(Pr.radToDeg(s.yfov),s.aspectRatio||1,s.znear||1,s.zfar||2e6):n.type==="orthographic"&&(t=new Al(-s.xmag,s.xmag,s.ymag,-s.ymag,s.znear,s.zfar)),n.name&&(t.name=this.createUniqueName(n.name)),ui(t,n),Promise.resolve(t)}loadSkin(e){const t=this.json.skins[e],n=[];for(let s=0,a=t.joints.length;s<a;s++)n.push(this._loadNodeShallow(t.joints[s]));return t.inverseBindMatrices!==void 0?n.push(this.getDependency("accessor",t.inverseBindMatrices)):n.push(null),Promise.all(n).then(function(s){const a=s.pop(),r=s,o=[],l=[];for(let c=0,h=r.length;c<h;c++){const d=r[c];if(d){o.push(d);const u=new Xe;a!==null&&u.fromArray(a.array,c*16),l.push(u)}else console.warn('THREE.GLTFLoader: Joint "%s" could not be found.',t.joints[c])}return new xd(o,l)})}loadAnimation(e){const t=this.json,n=this,s=t.animations[e],a=s.name?s.name:"animation_"+e,r=[],o=[],l=[],c=[],h=[];for(let d=0,u=s.channels.length;d<u;d++){const f=s.channels[d],g=s.samplers[f.sampler],b=f.target,m=b.node,p=s.parameters!==void 0?s.parameters[g.input]:g.input,x=s.parameters!==void 0?s.parameters[g.output]:g.output;b.node!==void 0&&(r.push(this.getDependency("node",m)),o.push(this.getDependency("accessor",p)),l.push(this.getDependency("accessor",x)),c.push(g),h.push(b))}return Promise.all([Promise.all(r),Promise.all(o),Promise.all(l),Promise.all(c),Promise.all(h)]).then(function(d){const u=d[0],f=d[1],g=d[2],b=d[3],m=d[4],p=[];for(let y=0,v=u.length;y<v;y++){const S=u[y],T=f[y],_=g[y],M=b[y],D=m[y];if(S===void 0)continue;S.updateMatrix&&S.updateMatrix();const A=n._createAnimationTracks(S,T,_,M,D);if(A)for(let R=0;R<A.length;R++)p.push(A[R])}const x=new $b(a,void 0,p);return ui(x,s),x})}createNodeMesh(e){const t=this.json,n=this,s=t.nodes[e];return s.mesh===void 0?null:n.getDependency("mesh",s.mesh).then(function(a){const r=n._getNodeRef(n.meshCache,s.mesh,a);return s.weights!==void 0&&r.traverse(function(o){if(o.isMesh)for(let l=0,c=s.weights.length;l<c;l++)o.morphTargetInfluences[l]=s.weights[l]}),r})}loadNode(e){const t=this.json,n=this,s=t.nodes[e],a=n._loadNodeShallow(e),r=[],o=s.children||[];for(let c=0,h=o.length;c<h;c++)r.push(n.getDependency("node",o[c]));const l=s.skin===void 0?Promise.resolve(null):n.getDependency("skin",s.skin);return Promise.all([a,Promise.all(r),l]).then(function(c){const h=c[0],d=c[1],u=c[2];u!==null&&h.traverse(function(f){f.isSkinnedMesh&&f.bind(u,Q2)});for(let f=0,g=d.length;f<g;f++)h.add(d[f]);if(h.userData.pivot!==void 0&&d.length>0){const f=h.userData.pivot,g=d[0];h.pivot=new N().fromArray(f),h.position.x-=f[0],h.position.y-=f[1],h.position.z-=f[2],g.position.set(0,0,0),delete h.userData.pivot}return h})}_loadNodeShallow(e){const t=this.json,n=this.extensions,s=this;if(this.nodeCache[e]!==void 0)return this.nodeCache[e];const a=t.nodes[e],r=a.name?s.createUniqueName(a.name):"",o=[],l=s._invokeOne(function(c){return c.createNodeMesh&&c.createNodeMesh(e)});return l&&o.push(l),a.camera!==void 0&&o.push(s.getDependency("camera",a.camera).then(function(c){return s._getNodeRef(s.cameraCache,a.camera,c)})),s._invokeAll(function(c){return c.createNodeAttachment&&c.createNodeAttachment(e)}).forEach(function(c){o.push(c)}),this.nodeCache[e]=Promise.all(o).then(function(c){let h;if(a.isBone===!0?h=new vm:c.length>1?h=new jn:c.length===1?h=c[0]:h=new St,h!==c[0])for(let d=0,u=c.length;d<u;d++)h.add(c[d]);if(a.name&&(h.userData.name=a.name,h.name=r),ui(h,a),a.extensions&&ys(n,h,a),a.matrix!==void 0){const d=new Xe;d.fromArray(a.matrix),h.applyMatrix4(d)}else a.translation!==void 0&&h.position.fromArray(a.translation),a.rotation!==void 0&&h.quaternion.fromArray(a.rotation),a.scale!==void 0&&h.scale.fromArray(a.scale);if(!s.associations.has(h))s.associations.set(h,{});else if(a.mesh!==void 0&&s.meshCache.refs[a.mesh]>1){const d=s.associations.get(h);s.associations.set(h,{...d})}return s.associations.get(h).nodes=e,h}),this.nodeCache[e]}loadScene(e){const t=this.extensions,n=this.json.scenes[e],s=this,a=new jn;n.name&&(a.name=s.createUniqueName(n.name)),ui(a,n),n.extensions&&ys(t,a,n);const r=n.nodes||[],o=[];for(let l=0,c=r.length;l<c;l++)o.push(s.getDependency("node",r[l]));return Promise.all(o).then(function(l){for(let h=0,d=l.length;h<d;h++){const u=l[h];u.parent!==null?a.add(y2(u)):a.add(u)}const c=h=>{const d=new Map;for(const[u,f]of s.associations)(u instanceof $n||u instanceof Bt)&&d.set(u,f);return h.traverse(u=>{const f=s.associations.get(u);f!=null&&d.set(u,f)}),d};return s.associations=c(a),a})}_createAnimationTracks(e,t,n,s,a){const r=[],o=e.name?e.name:e.uuid,l=[];function c(f){f.morphTargetInfluences&&l.push(f.name?f.name:f.uuid)}es[a.path]===es.weights?(c(e),e.isGroup&&e.children.forEach(c)):l.push(o);let h;switch(es[a.path]){case es.weights:h=Nr;break;case es.rotation:h=Fr;break;case es.translation:case es.scale:h=cl;break;default:switch(n.itemSize){case 1:h=Nr;break;case 2:case 3:default:h=cl;break}break}const d=s.interpolation!==void 0?j2[s.interpolation]:Ar,u=this._getArrayFromAccessor(n);for(let f=0,g=l.length;f<g;f++){const b=new h(l[f]+"."+es[a.path],t.array,u,d);s.interpolation==="CUBICSPLINE"&&this._createCubicSplineTrackInterpolant(b),r.push(b)}return r}_getArrayFromAccessor(e){let t=e.array;if(e.normalized){const n=Oh(t.constructor),s=new Float32Array(t.length);for(let a=0,r=t.length;a<r;a++)s[a]=t[a]*n;t=s}return t}_createCubicSplineTrackInterpolant(e){e.createInterpolant=function(n){const s=this instanceof Fr?X2:Km;return new s(this.times,this.values,this.getValueSize()/3,n)},e.createInterpolant.isInterpolantFactoryMethodGLTFCubicSpline=!0}}function tM(i,e,t){const n=e.attributes,s=new kn;if(n.POSITION!==void 0){const o=t.json.accessors[n.POSITION],l=o.min,c=o.max;if(l!==void 0&&c!==void 0){if(s.set(new N(l[0],l[1],l[2]),new N(c[0],c[1],c[2])),o.normalized){const h=Oh(ba[o.componentType]);s.min.multiplyScalar(h),s.max.multiplyScalar(h)}}else{console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.");return}}else return;const a=e.targets;if(a!==void 0){const o=new N,l=new N;for(let c=0,h=a.length;c<h;c++){const d=a[c];if(d.POSITION!==void 0){const u=t.json.accessors[d.POSITION],f=u.min,g=u.max;if(f!==void 0&&g!==void 0){if(l.setX(Math.max(Math.abs(f[0]),Math.abs(g[0]))),l.setY(Math.max(Math.abs(f[1]),Math.abs(g[1]))),l.setZ(Math.max(Math.abs(f[2]),Math.abs(g[2]))),u.normalized){const b=Oh(ba[u.componentType]);l.multiplyScalar(b)}o.max(l)}else console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.")}}s.expandByVector(o)}i.boundingBox=s;const r=new wi;s.getCenter(r.center),r.radius=s.min.distanceTo(s.max)/2,i.boundingSphere=r}function Vf(i,e,t){const n=e.attributes,s=[];function a(r,o){return t.getDependency("accessor",r).then(function(l){i.setAttribute(o,l)})}for(const r in n){const o=Uh[r]||r.toLowerCase();o in i.attributes||s.push(a(n[r],o))}if(e.indices!==void 0&&!i.index){const r=t.getDependency("accessor",e.indices).then(function(o){i.setIndex(o)});s.push(r)}return st.workingColorSpace!==En&&"COLOR_0"in n&&console.warn(`THREE.GLTFLoader: Converting vertex colors from "srgb-linear" to "${st.workingColorSpace}" not supported.`),ui(i,e),tM(i,e,t),Promise.all(s).then(function(){return e.targets!==void 0?$2(i,e.targets,t):i})}class nM extends n_{constructor(e){super(e),this.type=jt}parse(e){const r=function(M,D){switch(M){case 1:throw new Error("THREE.HDRLoader: Read Error: "+(D||""));case 2:throw new Error("THREE.HDRLoader: Write Error: "+(D||""));case 3:throw new Error("THREE.HDRLoader: Bad File Format: "+(D||""));default:case 4:throw new Error("THREE.HDRLoader: Memory Error: "+(D||""))}},d=function(M,D,A){D=D||1024;let L=M.pos,F=-1,C=0,k="",z=String.fromCharCode.apply(null,new Uint16Array(M.subarray(L,L+128)));for(;0>(F=z.indexOf(`
`))&&C<D&&L<M.byteLength;)k+=z,C+=z.length,L+=128,z=String.fromCharCode.apply(null,new Uint16Array(M.subarray(L,L+128)));return-1<F?(M.pos+=C+F+1,k+z.slice(0,F)):!1},u=function(M){const D=/^#\?(\S+)/,A=/^\s*GAMMA\s*=\s*(\d+(\.\d+)?)\s*$/,R=/^\s*EXPOSURE\s*=\s*(\d+(\.\d+)?)\s*$/,L=/^\s*FORMAT=(\S+)\s*$/,F=/^\s*\-Y\s+(\d+)\s+\+X\s+(\d+)\s*$/,C={valid:0,string:"",comments:"",programtype:"RGBE",format:"",gamma:1,exposure:1,width:0,height:0};let k,z;for((M.pos>=M.byteLength||!(k=d(M)))&&r(1,"no header found"),(z=k.match(D))||r(3,"bad initial token"),C.valid|=1,C.programtype=z[1],C.string+=k+`
`;k=d(M),k!==!1;){if(C.string+=k+`
`,k.charAt(0)==="#"){C.comments+=k+`
`;continue}if((z=k.match(A))&&(C.gamma=parseFloat(z[1])),(z=k.match(R))&&(C.exposure=parseFloat(z[1])),(z=k.match(L))&&(C.valid|=2,C.format=z[1]),(z=k.match(F))&&(C.valid|=4,C.height=parseInt(z[1],10),C.width=parseInt(z[2],10)),C.valid&2&&C.valid&4)break}return C.valid&2||r(3,"missing format specifier"),C.valid&4||r(3,"missing image size specifier"),C},f=function(M,D,A){const R=D;if(R<8||R>32767||M[0]!==2||M[1]!==2||M[2]&128)return new Uint8Array(M);R!==(M[2]<<8|M[3])&&r(3,"wrong scanline width");const L=new Uint8Array(4*D*A);L.length||r(4,"unable to allocate buffer space");let F=0,C=0;const k=4*R,z=new Uint8Array(4),H=new Uint8Array(k);let J=A;for(;J>0&&C<M.byteLength;){C+4>M.byteLength&&r(1),z[0]=M[C++],z[1]=M[C++],z[2]=M[C++],z[3]=M[C++],(z[0]!=2||z[1]!=2||(z[2]<<8|z[3])!=R)&&r(3,"bad rgbe scanline format");let G=0,j;for(;G<k&&C<M.byteLength;){j=M[C++];const he=j>128;if(he&&(j-=128),(j===0||G+j>k)&&r(3,"bad scanline data"),he){const re=M[C++];for(let V=0;V<j;V++)H[G++]=re}else H.set(M.subarray(C,C+j),G),G+=j,C+=j}const ee=R;for(let he=0;he<ee;he++){let re=0;L[F]=H[he+re],re+=R,L[F+1]=H[he+re],re+=R,L[F+2]=H[he+re],re+=R,L[F+3]=H[he+re],F+=4}J--}return L},g=function(M,D,A,R){const L=M[D+3],F=Math.pow(2,L-128)/255;A[R+0]=M[D+0]*F,A[R+1]=M[D+1]*F,A[R+2]=M[D+2]*F,A[R+3]=1},b=function(M,D,A,R){const L=M[D+3],F=Math.pow(2,L-128)/255;A[R+0]=Zr.toHalfFloat(Math.min(M[D+0]*F,65504)),A[R+1]=Zr.toHalfFloat(Math.min(M[D+1]*F,65504)),A[R+2]=Zr.toHalfFloat(Math.min(M[D+2]*F,65504)),A[R+3]=Zr.toHalfFloat(1)},m=new Uint8Array(e);m.pos=0;const p=u(m),x=p.width,y=p.height,v=f(m.subarray(m.pos),x,y);let S,T,_;switch(this.type){case wn:_=v.length/4;const M=new Float32Array(_*4);for(let A=0;A<_;A++)g(v,A*4,M,A*4);S=M,T=wn;break;case jt:_=v.length/4;const D=new Uint16Array(_*4);for(let A=0;A<_;A++)b(v,A*4,D,A*4);S=D,T=jt;break;default:throw new Error("THREE.HDRLoader: Unsupported type: "+this.type)}return{width:x,height:y,data:S,header:p.string,gamma:p.gamma,exposure:p.exposure,type:T,colorSpace:En,minFilter:Nt,magFilter:Nt,generateMipmaps:!1,flipY:!0}}setDataType(e){return this.type=e,this}}class iM{previous=0;slow=0;fast=0;sample(e,t,n){const s=e-this.previous;return this.previous=e,s<=0||s>500?(this.fast=this.slow=0,n):(this.slow=t>24||s>24?this.slow+s:0,this.fast=t<9&&s<24?this.fast+s:0,this.slow>=2e3?(this.slow=0,n==="high"?"medium":"low"):this.fast>=5e3?(this.fast=0,n==="low"?"medium":"high"):n)}}const _a={uniforms:{tDiffuse:{value:null},opacity:{value:1}},vertexShader:`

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


		}`},sM={uniforms:{tDiffuse:{value:null},luminosityThreshold:{value:1},smoothWidth:{value:1},defaultColor:{value:new Ie(0)},defaultOpacity:{value:0}},vertexShader:`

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

		}`};class Aa extends Ld{constructor(e,t=1,n,s){super(),this.strength=t,this.radius=n,this.threshold=s,this.resolution=e!==void 0?new Ee(e.x,e.y):new Ee(256,256),this.clearColor=new Ie(0,0,0),this.needsSwap=!1,this.renderTargetsHorizontal=[],this.renderTargetsVertical=[],this.nMips=5;let a=Math.round(this.resolution.x/2),r=Math.round(this.resolution.y/2);this.renderTargetBright=new _n(a,r,{type:jt,depthBuffer:!1}),this.renderTargetBright.texture.name="UnrealBloomPass.bright",this.renderTargetBright.texture.generateMipmaps=!1;for(let h=0;h<this.nMips;h++){const d=new _n(a,r,{type:jt,depthBuffer:!1});d.texture.name="UnrealBloomPass.h"+h,d.texture.generateMipmaps=!1,this.renderTargetsHorizontal.push(d);const u=new _n(a,r,{type:jt,depthBuffer:!1});u.texture.name="UnrealBloomPass.v"+h,u.texture.generateMipmaps=!1,this.renderTargetsVertical.push(u),a=Math.round(a/2),r=Math.round(r/2)}const o=sM;this.highPassUniforms=Gi.clone(o.uniforms),this.highPassUniforms.luminosityThreshold.value=s,this.highPassUniforms.smoothWidth.value=.01,this.materialHighPassFilter=new It({uniforms:this.highPassUniforms,vertexShader:o.vertexShader,fragmentShader:o.fragmentShader}),this.separableBlurMaterials=[];const l=[6,10,14,18,22];a=Math.round(this.resolution.x/2),r=Math.round(this.resolution.y/2);for(let h=0;h<this.nMips;h++)this.separableBlurMaterials.push(this._getSeparableBlurMaterial(l[h])),this.separableBlurMaterials[h].uniforms.invSize.value=new Ee(1/a,1/r),a=Math.round(a/2),r=Math.round(r/2);this.compositeMaterial=this._getCompositeMaterial(this.nMips),this.compositeMaterial.uniforms.blurTexture1.value=this.renderTargetsVertical[0].texture,this.compositeMaterial.uniforms.blurTexture2.value=this.renderTargetsVertical[1].texture,this.compositeMaterial.uniforms.blurTexture3.value=this.renderTargetsVertical[2].texture,this.compositeMaterial.uniforms.blurTexture4.value=this.renderTargetsVertical[3].texture,this.compositeMaterial.uniforms.blurTexture5.value=this.renderTargetsVertical[4].texture,this.compositeMaterial.uniforms.bloomStrength.value=t,this.compositeMaterial.uniforms.bloomRadius.value=.1;const c=[1,.8,.6,.4,.2];this.compositeMaterial.uniforms.bloomFactors.value=c,this.bloomTintColors=[new N(1,1,1),new N(1,1,1),new N(1,1,1),new N(1,1,1),new N(1,1,1)],this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,this.copyUniforms=Gi.clone(_a.uniforms),this.blendMaterial=new It({uniforms:this.copyUniforms,vertexShader:_a.vertexShader,fragmentShader:_a.fragmentShader,premultipliedAlpha:!0,blending:yr,depthTest:!1,depthWrite:!1,transparent:!0}),this._oldClearColor=new Ie,this._oldClearAlpha=1,this._basic=new Kn,this._fsQuad=new Id(null)}dispose(){for(let e=0;e<this.renderTargetsHorizontal.length;e++)this.renderTargetsHorizontal[e].dispose();for(let e=0;e<this.renderTargetsVertical.length;e++)this.renderTargetsVertical[e].dispose();this.renderTargetBright.dispose();for(let e=0;e<this.separableBlurMaterials.length;e++)this.separableBlurMaterials[e].dispose();this.compositeMaterial.dispose(),this.blendMaterial.dispose(),this._basic.dispose(),this._fsQuad.dispose()}setSize(e,t){let n=Math.round(e/2),s=Math.round(t/2);this.renderTargetBright.setSize(n,s);for(let a=0;a<this.nMips;a++)this.renderTargetsHorizontal[a].setSize(n,s),this.renderTargetsVertical[a].setSize(n,s),this.separableBlurMaterials[a].uniforms.invSize.value=new Ee(1/n,1/s),n=Math.round(n/2),s=Math.round(s/2)}render(e,t,n,s,a){e.getClearColor(this._oldClearColor),this._oldClearAlpha=e.getClearAlpha();const r=e.autoClear;e.autoClear=!1,e.setClearColor(this.clearColor,0),a&&e.state.buffers.stencil.setTest(!1),this.renderToScreen&&(this._fsQuad.material=this._basic,this._basic.map=n.texture,e.setRenderTarget(null),e.clear(),this._fsQuad.render(e)),this.highPassUniforms.tDiffuse.value=n.texture,this.highPassUniforms.luminosityThreshold.value=this.threshold,this._fsQuad.material=this.materialHighPassFilter,e.setRenderTarget(this.renderTargetBright),e.clear(),this._fsQuad.render(e);let o=this.renderTargetBright;for(let l=0;l<this.nMips;l++)this._fsQuad.material=this.separableBlurMaterials[l],this.separableBlurMaterials[l].uniforms.colorTexture.value=o.texture,this.separableBlurMaterials[l].uniforms.direction.value=Aa.BlurDirectionX,e.setRenderTarget(this.renderTargetsHorizontal[l]),e.clear(),this._fsQuad.render(e),this.separableBlurMaterials[l].uniforms.colorTexture.value=this.renderTargetsHorizontal[l].texture,this.separableBlurMaterials[l].uniforms.direction.value=Aa.BlurDirectionY,e.setRenderTarget(this.renderTargetsVertical[l]),e.clear(),this._fsQuad.render(e),o=this.renderTargetsVertical[l];this._fsQuad.material=this.compositeMaterial,this.compositeMaterial.uniforms.bloomStrength.value=this.strength,this.compositeMaterial.uniforms.bloomRadius.value=this.radius,this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,e.setRenderTarget(this.renderTargetsHorizontal[0]),e.clear(),this._fsQuad.render(e),this._fsQuad.material=this.blendMaterial,this.copyUniforms.tDiffuse.value=this.renderTargetsHorizontal[0].texture,a&&e.state.buffers.stencil.setTest(!0),this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(n),this._fsQuad.render(e)),e.setClearColor(this._oldClearColor,this._oldClearAlpha),e.autoClear=r}_getSeparableBlurMaterial(e){const t=[],n=e/3;for(let r=0;r<e;r++)t.push(.39894*Math.exp(-.5*r*r/(n*n))/n);const s=[],a=[];for(let r=1;r<e;r+=2){const o=t[r],l=r+1<e?t[r+1]:0,c=o+l;s.push((r*o+(r+1)*l)/c),a.push(c)}return new It({defines:{KERNEL_PAIRS:s.length},uniforms:{colorTexture:{value:null},invSize:{value:new Ee(.5,.5)},direction:{value:new Ee(.5,.5)},centerWeight:{value:t[0]},gaussianOffsets:{value:s},gaussianWeights:{value:a}},vertexShader:`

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

				}`})}_getCompositeMaterial(e){return new It({defines:{NUM_MIPS:e},uniforms:{blurTexture1:{value:null},blurTexture2:{value:null},blurTexture3:{value:null},blurTexture4:{value:null},blurTexture5:{value:null},bloomStrength:{value:1},bloomFactors:{value:null},bloomTintColors:{value:null},bloomRadius:{value:0}},vertexShader:`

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

				}`})}}Aa.BlurDirectionX=new Ee(1,0);Aa.BlurDirectionY=new Ee(0,1);const wo={defines:{PERSPECTIVE_CAMERA:1,SAMPLES:16,NORMAL_VECTOR_TYPE:1,SCREEN_SPACE_RADIUS:0,SCREEN_SPACE_RADIUS_SCALE:100,SCENE_CLIP_BOX:0},uniforms:{tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new Ee},cameraNear:{value:null},cameraFar:{value:null},cameraProjectionMatrix:{value:new Xe},cameraProjectionMatrixInverse:{value:new Xe},cameraWorldMatrix:{value:new Xe},radius:{value:.25},distanceExponent:{value:1},thickness:{value:1},distanceFallOff:{value:1},scale:{value:1},sceneBoxMin:{value:new N(-1,-1,-1)},sceneBoxMax:{value:new N(1,1,1)}},vertexShader:`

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
		}`},To={defines:{PERSPECTIVE_CAMERA:1},uniforms:{tDepth:{value:null},cameraNear:{value:null},cameraFar:{value:null}},vertexShader:`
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

		}`},xc={uniforms:{tDiffuse:{value:null},intensity:{value:1}},vertexShader:`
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
		}`};function aM(i=5){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=rM(e),n=t.length,s=new Uint8Array(n*4);for(let r=0;r<n;++r){const o=t[r],l=2*Math.PI*o/n,c=new N(Math.cos(l),Math.sin(l),0).normalize();s[r*4]=(c.x*.5+.5)*255,s[r*4+1]=(c.y*.5+.5)*255,s[r*4+2]=127,s[r*4+3]=255}const a=new Os(s,e,e);return a.wrapS=Jn,a.wrapT=Jn,a.needsUpdate=!0,a}function rM(i){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=e*e,n=Array(t).fill(0);let s=Math.floor(e/2),a=e-1;for(let r=1;r<=t;){if(s===-1&&a===e?(a=e-2,s=0):(a===e&&(a=0),s<0&&(s=e-1)),n[s*e+a]!==0){a-=2,s++;continue}else n[s*e+a]=r++;a++,s--}return n}const Eo={defines:{SAMPLES:16,SAMPLE_VECTORS:$m(16,2,1),NORMAL_VECTOR_TYPE:1},uniforms:{tDiffuse:{value:null},tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new Ee},cameraProjectionMatrixInverse:{value:new Xe},lumaPhi:{value:5},depthPhi:{value:5},normalPhi:{value:5},radius:{value:4},index:{value:0}},vertexShader:`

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
		}`};function $m(i,e,t){const n=oM(i,e,t);let s="vec3[SAMPLES](";for(let a=0;a<i;a++){const r=n[a];s+=`vec3(${r.x}, ${r.y}, ${r.z})${a<i-1?",":")"}`}return s}function oM(i,e,t){const n=[];for(let s=0;s<i;s++){const a=2*Math.PI*e*s/i,r=Math.pow(s/(i-1),t);n.push(new N(Math.cos(a),Math.sin(a),r))}return n}class lM{constructor(e=Math){this.grad3=[[1,1,0],[-1,1,0],[1,-1,0],[-1,-1,0],[1,0,1],[-1,0,1],[1,0,-1],[-1,0,-1],[0,1,1],[0,-1,1],[0,1,-1],[0,-1,-1]],this.grad4=[[0,1,1,1],[0,1,1,-1],[0,1,-1,1],[0,1,-1,-1],[0,-1,1,1],[0,-1,1,-1],[0,-1,-1,1],[0,-1,-1,-1],[1,0,1,1],[1,0,1,-1],[1,0,-1,1],[1,0,-1,-1],[-1,0,1,1],[-1,0,1,-1],[-1,0,-1,1],[-1,0,-1,-1],[1,1,0,1],[1,1,0,-1],[1,-1,0,1],[1,-1,0,-1],[-1,1,0,1],[-1,1,0,-1],[-1,-1,0,1],[-1,-1,0,-1],[1,1,1,0],[1,1,-1,0],[1,-1,1,0],[1,-1,-1,0],[-1,1,1,0],[-1,1,-1,0],[-1,-1,1,0],[-1,-1,-1,0]],this.p=[];for(let t=0;t<256;t++)this.p[t]=Math.floor(e.random()*256);this.perm=[];for(let t=0;t<512;t++)this.perm[t]=this.p[t&255];this.simplex=[[0,1,2,3],[0,1,3,2],[0,0,0,0],[0,2,3,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,3,0],[0,2,1,3],[0,0,0,0],[0,3,1,2],[0,3,2,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,3,2,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,0,3],[0,0,0,0],[1,3,0,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,3,0,1],[2,3,1,0],[1,0,2,3],[1,0,3,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,3,1],[0,0,0,0],[2,1,3,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,1,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,0,1,2],[3,0,2,1],[0,0,0,0],[3,1,2,0],[2,1,0,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,1,0,2],[0,0,0,0],[3,2,0,1],[3,2,1,0]]}noise(e,t){let n,s,a;const r=.5*(Math.sqrt(3)-1),o=(e+t)*r,l=Math.floor(e+o),c=Math.floor(t+o),h=(3-Math.sqrt(3))/6,d=(l+c)*h,u=l-d,f=c-d,g=e-u,b=t-f;let m,p;g>b?(m=1,p=0):(m=0,p=1);const x=g-m+h,y=b-p+h,v=g-1+2*h,S=b-1+2*h,T=l&255,_=c&255,M=this.perm[T+this.perm[_]]%12,D=this.perm[T+m+this.perm[_+p]]%12,A=this.perm[T+1+this.perm[_+1]]%12;let R=.5-g*g-b*b;R<0?n=0:(R*=R,n=R*R*this._dot(this.grad3[M],g,b));let L=.5-x*x-y*y;L<0?s=0:(L*=L,s=L*L*this._dot(this.grad3[D],x,y));let F=.5-v*v-S*S;return F<0?a=0:(F*=F,a=F*F*this._dot(this.grad3[A],v,S)),70*(n+s+a)}noise3d(e,t,n){let s,a,r,o;const c=(e+t+n)*.3333333333333333,h=Math.floor(e+c),d=Math.floor(t+c),u=Math.floor(n+c),f=1/6,g=(h+d+u)*f,b=h-g,m=d-g,p=u-g,x=e-b,y=t-m,v=n-p;let S,T,_,M,D,A;x>=y?y>=v?(S=1,T=0,_=0,M=1,D=1,A=0):x>=v?(S=1,T=0,_=0,M=1,D=0,A=1):(S=0,T=0,_=1,M=1,D=0,A=1):y<v?(S=0,T=0,_=1,M=0,D=1,A=1):x<v?(S=0,T=1,_=0,M=0,D=1,A=1):(S=0,T=1,_=0,M=1,D=1,A=0);const R=x-S+f,L=y-T+f,F=v-_+f,C=x-M+2*f,k=y-D+2*f,z=v-A+2*f,H=x-1+3*f,J=y-1+3*f,G=v-1+3*f,j=h&255,ee=d&255,he=u&255,re=this.perm[j+this.perm[ee+this.perm[he]]]%12,V=this.perm[j+S+this.perm[ee+T+this.perm[he+_]]]%12,se=this.perm[j+M+this.perm[ee+D+this.perm[he+A]]]%12,me=this.perm[j+1+this.perm[ee+1+this.perm[he+1]]]%12;let we=.6-x*x-y*y-v*v;we<0?s=0:(we*=we,s=we*we*this._dot3(this.grad3[re],x,y,v));let le=.6-R*R-L*L-F*F;le<0?a=0:(le*=le,a=le*le*this._dot3(this.grad3[V],R,L,F));let _e=.6-C*C-k*k-z*z;_e<0?r=0:(_e*=_e,r=_e*_e*this._dot3(this.grad3[se],C,k,z));let ne=.6-H*H-J*J-G*G;return ne<0?o=0:(ne*=ne,o=ne*ne*this._dot3(this.grad3[me],H,J,G)),32*(s+a+r+o)}noise4d(e,t,n,s){const a=this.grad4,r=this.simplex,o=this.perm,l=(Math.sqrt(5)-1)/4,c=(5-Math.sqrt(5))/20;let h,d,u,f,g;const b=(e+t+n+s)*l,m=Math.floor(e+b),p=Math.floor(t+b),x=Math.floor(n+b),y=Math.floor(s+b),v=(m+p+x+y)*c,S=m-v,T=p-v,_=x-v,M=y-v,D=e-S,A=t-T,R=n-_,L=s-M,F=D>A?32:0,C=D>R?16:0,k=A>R?8:0,z=D>L?4:0,H=A>L?2:0,J=R>L?1:0,G=F+C+k+z+H+J,j=r[G][0]>=3?1:0,ee=r[G][1]>=3?1:0,he=r[G][2]>=3?1:0,re=r[G][3]>=3?1:0,V=r[G][0]>=2?1:0,se=r[G][1]>=2?1:0,me=r[G][2]>=2?1:0,we=r[G][3]>=2?1:0,le=r[G][0]>=1?1:0,_e=r[G][1]>=1?1:0,ne=r[G][2]>=1?1:0,ie=r[G][3]>=1?1:0,ae=D-j+c,Fe=A-ee+c,De=R-he+c,He=L-re+c,Ve=D-V+2*c,lt=A-se+2*c,je=R-me+2*c,an=L-we+2*c,Et=D-le+3*c,Gt=A-_e+3*c,Ht=R-ne+3*c,Vt=L-ie+3*c,B=D-1+4*c,Mt=A-1+4*c,ht=R-1+4*c,ft=L-1+4*c,ge=m&255,At=p&255,Ue=x&255,Ge=y&255,P=o[ge+o[At+o[Ue+o[Ge]]]]%32,w=o[ge+j+o[At+ee+o[Ue+he+o[Ge+re]]]]%32,W=o[ge+V+o[At+se+o[Ue+me+o[Ge+we]]]]%32,oe=o[ge+le+o[At+_e+o[Ue+ne+o[Ge+ie]]]]%32,te=o[ge+1+o[At+1+o[Ue+1+o[Ge+1]]]]%32;let de=.6-D*D-A*A-R*R-L*L;de<0?h=0:(de*=de,h=de*de*this._dot4(a[P],D,A,R,L));let pe=.6-ae*ae-Fe*Fe-De*De-He*He;pe<0?d=0:(pe*=pe,d=pe*pe*this._dot4(a[w],ae,Fe,De,He));let $=.6-Ve*Ve-lt*lt-je*je-an*an;$<0?u=0:($*=$,u=$*$*this._dot4(a[W],Ve,lt,je,an));let Z=.6-Et*Et-Gt*Gt-Ht*Ht-Vt*Vt;Z<0?f=0:(Z*=Z,f=Z*Z*this._dot4(a[oe],Et,Gt,Ht,Vt));let ue=.6-B*B-Mt*Mt-ht*ht-ft*ft;return ue<0?g=0:(ue*=ue,g=ue*ue*this._dot4(a[te],B,Mt,ht,ft)),27*(h+d+u+f+g)}_dot(e,t,n){return e[0]*t+e[1]*n}_dot3(e,t,n,s){return e[0]*t+e[1]*n+e[2]*s}_dot4(e,t,n,s,a){return e[0]*t+e[1]*n+e[2]*s+e[3]*a}}class fi extends Ld{constructor(e,t,n=512,s=512,a,r,o){super(),this.width=n,this.height=s,this.clear=!0,this.camera=t,this.scene=e,this.output=0,this._renderGBuffer=!0,this._visibilityCache=[],this.blendIntensity=1,this.pdRings=2,this.pdRadiusExponent=2,this.pdSamples=16,this.gtaoNoiseTexture=aM(),this.pdNoiseTexture=this._generateNoise(),this.gtaoRenderTarget=new _n(this.width,this.height,{type:jt,depthBuffer:!1}),this.pdRenderTarget=this.gtaoRenderTarget.clone(),this.gtaoMaterial=new It({defines:Object.assign({},wo.defines),uniforms:Gi.clone(wo.uniforms),vertexShader:wo.vertexShader,fragmentShader:wo.fragmentShader,blending:yn,depthTest:!1,depthWrite:!1}),this.gtaoMaterial.defines.PERSPECTIVE_CAMERA=this.camera.isPerspectiveCamera?1:0,this.gtaoMaterial.uniforms.tNoise.value=this.gtaoNoiseTexture,this.gtaoMaterial.uniforms.resolution.value.set(this.width,this.height),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.normalMaterial=new Ob,this.normalMaterial.blending=yn,this.pdMaterial=new It({defines:Object.assign({},Eo.defines),uniforms:Gi.clone(Eo.uniforms),vertexShader:Eo.vertexShader,fragmentShader:Eo.fragmentShader,depthTest:!1,depthWrite:!1}),this.pdMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.pdMaterial.uniforms.tNoise.value=this.pdNoiseTexture,this.pdMaterial.uniforms.resolution.value.set(this.width,this.height),this.pdMaterial.uniforms.lumaPhi.value=10,this.pdMaterial.uniforms.depthPhi.value=2,this.pdMaterial.uniforms.normalPhi.value=3,this.pdMaterial.uniforms.radius.value=8,this.depthRenderMaterial=new It({defines:Object.assign({},To.defines),uniforms:Gi.clone(To.uniforms),vertexShader:To.vertexShader,fragmentShader:To.fragmentShader,blending:yn}),this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this.copyMaterial=new It({uniforms:Gi.clone(_a.uniforms),vertexShader:_a.vertexShader,fragmentShader:_a.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blendSrc:Xc,blendDst:ir,blendEquation:_i,blendSrcAlpha:qc,blendDstAlpha:ir,blendEquationAlpha:_i}),this.blendMaterial=new It({uniforms:Gi.clone(xc.uniforms),vertexShader:xc.vertexShader,fragmentShader:xc.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blending:Hp,blendSrc:Xc,blendDst:ir,blendEquation:_i,blendSrcAlpha:qc,blendDstAlpha:ir,blendEquationAlpha:_i}),this._fsQuad=new Id(null),this._originalClearColor=new Ie,this.setGBuffer(a?a.depthTexture:void 0,a?a.normalTexture:void 0),r!==void 0&&this.updateGtaoMaterial(r),o!==void 0&&this.updatePdMaterial(o)}setSize(e,t){this.width=e,this.height=t,this.gtaoRenderTarget.setSize(e,t),this.normalRenderTarget&&this.normalRenderTarget.setSize(e,t),this.pdRenderTarget.setSize(e,t),this.gtaoMaterial.uniforms.resolution.value.set(e,t),this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.pdMaterial.uniforms.resolution.value.set(e,t),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse)}dispose(){this.gtaoNoiseTexture.dispose(),this.pdNoiseTexture.dispose(),this.normalRenderTarget&&this.normalRenderTarget.dispose(),this.gtaoRenderTarget.dispose(),this.pdRenderTarget.dispose(),this.normalMaterial.dispose(),this.pdMaterial.dispose(),this.copyMaterial.dispose(),this.depthRenderMaterial.dispose(),this._fsQuad.dispose()}get gtaoMap(){return this.pdRenderTarget.texture}setGBuffer(e,t){if(e!==void 0)this.depthTexture=e,this.normalTexture=t,this._renderGBuffer=!1;else{if(this.normalRenderTarget===void 0){const s=new ks;s.format=Hi,s.type=Fs,this.normalRenderTarget=new _n(this.width,this.height,{minFilter:Ft,magFilter:Ft,type:jt,depthTexture:s})}this.depthTexture=this.normalRenderTarget.depthTexture,this.normalTexture=this.normalRenderTarget.texture,this._renderGBuffer=!0}const n=this.normalTexture?1:0;this.gtaoMaterial.defines.NORMAL_VECTOR_TYPE=n,this.gtaoMaterial.needsUpdate=!0,this.gtaoMaterial.uniforms.tNormal.value=this.normalTexture,this.gtaoMaterial.uniforms.tDepth.value=this.depthTexture,this.pdMaterial.defines.NORMAL_VECTOR_TYPE=n,this.pdMaterial.needsUpdate=!0,this.pdMaterial.uniforms.tNormal.value=this.normalTexture,this.pdMaterial.uniforms.tDepth.value=this.depthTexture,this.depthRenderMaterial.uniforms.tDepth.value=this.depthTexture}setSceneClipBox(e){e?(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX!==1,this.gtaoMaterial.defines.SCENE_CLIP_BOX=1,this.gtaoMaterial.uniforms.sceneBoxMin.value.copy(e.min),this.gtaoMaterial.uniforms.sceneBoxMax.value.copy(e.max)):(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX===0,this.gtaoMaterial.defines.SCENE_CLIP_BOX=0)}updateGtaoMaterial(e){e.radius!==void 0&&(this.gtaoMaterial.uniforms.radius.value=e.radius),e.distanceExponent!==void 0&&(this.gtaoMaterial.uniforms.distanceExponent.value=e.distanceExponent),e.thickness!==void 0&&(this.gtaoMaterial.uniforms.thickness.value=e.thickness),e.distanceFallOff!==void 0&&(this.gtaoMaterial.uniforms.distanceFallOff.value=e.distanceFallOff,this.gtaoMaterial.needsUpdate=!0),e.scale!==void 0&&(this.gtaoMaterial.uniforms.scale.value=e.scale),e.samples!==void 0&&e.samples!==this.gtaoMaterial.defines.SAMPLES&&(this.gtaoMaterial.defines.SAMPLES=e.samples,this.gtaoMaterial.needsUpdate=!0),e.screenSpaceRadius!==void 0&&(e.screenSpaceRadius?1:0)!==this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS&&(this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS=e.screenSpaceRadius?1:0,this.gtaoMaterial.needsUpdate=!0)}updatePdMaterial(e){let t=!1;e.lumaPhi!==void 0&&(this.pdMaterial.uniforms.lumaPhi.value=e.lumaPhi),e.depthPhi!==void 0&&(this.pdMaterial.uniforms.depthPhi.value=e.depthPhi),e.normalPhi!==void 0&&(this.pdMaterial.uniforms.normalPhi.value=e.normalPhi),e.radius!==void 0&&e.radius!==this.radius&&(this.pdMaterial.uniforms.radius.value=e.radius),e.radiusExponent!==void 0&&e.radiusExponent!==this.pdRadiusExponent&&(this.pdRadiusExponent=e.radiusExponent,t=!0),e.rings!==void 0&&e.rings!==this.pdRings&&(this.pdRings=e.rings,t=!0),e.samples!==void 0&&e.samples!==this.pdSamples&&(this.pdSamples=e.samples,t=!0),t&&(this.pdMaterial.defines.SAMPLES=this.pdSamples,this.pdMaterial.defines.SAMPLE_VECTORS=$m(this.pdSamples,this.pdRings,this.pdRadiusExponent),this.pdMaterial.needsUpdate=!0)}render(e,t,n){switch(this._renderGBuffer&&(this._overrideVisibility(),this._renderOverride(e,this.normalMaterial,this.normalRenderTarget,7829503,1),this._restoreVisibility()),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.gtaoMaterial.uniforms.cameraWorldMatrix.value.copy(this.camera.matrixWorld),this._renderPass(e,this.gtaoMaterial,this.gtaoRenderTarget,16777215,1),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this._renderPass(e,this.pdMaterial,this.pdRenderTarget,16777215,1),this.output){case fi.OUTPUT.Off:break;case fi.OUTPUT.Diffuse:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=yn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case fi.OUTPUT.AO:this.copyMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.copyMaterial.blending=yn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case fi.OUTPUT.Denoise:this.copyMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this.copyMaterial.blending=yn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case fi.OUTPUT.Depth:this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this._renderPass(e,this.depthRenderMaterial,this.renderToScreen?null:t);break;case fi.OUTPUT.Normal:this.copyMaterial.uniforms.tDiffuse.value=this.normalTexture||null,this.copyMaterial.blending=yn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case fi.OUTPUT.Default:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=yn,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t),this.blendMaterial.uniforms.intensity.value=this.blendIntensity,this.blendMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this._renderPass(e,this.blendMaterial,this.renderToScreen?null:t);break;default:console.warn("THREE.GTAOPass: Unknown output type.")}}_renderPass(e,t,n,s,a){e.getClearColor(this._originalClearColor);const r=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s!=null&&(e.setClearColor(s),e.setClearAlpha(a||0),e.clear()),this._fsQuad.material=t,this._fsQuad.render(e),e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(r)}_renderOverride(e,t,n,s,a){e.getClearColor(this._originalClearColor);const r=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s=t.clearColor||s,a=t.clearAlpha||a,s!=null&&(e.setClearColor(s),e.setClearAlpha(a||0),e.clear()),this.scene.overrideMaterial=t,e.render(this.scene,this.camera),this.scene.overrideMaterial=null,e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(r)}_overrideVisibility(){const e=this.scene,t=this._visibilityCache;e.traverse(function(n){(n.isPoints||n.isLine||n.isLine2)&&n.visible&&(n.visible=!1,t.push(n))})}_restoreVisibility(){const e=this._visibilityCache;for(let t=0;t<e.length;t++)e[t].visible=!0;e.length=0}_generateNoise(e=64){const t=new lM,n=e*e*4,s=new Uint8Array(n);for(let r=0;r<e;r++)for(let o=0;o<e;o++){const l=r,c=o;s[(r*e+o)*4]=(t.noise(l,c)*.5+.5)*255,s[(r*e+o)*4+1]=(t.noise(l+e,c)*.5+.5)*255,s[(r*e+o)*4+2]=(t.noise(l,c+e)*.5+.5)*255,s[(r*e+o)*4+3]=(t.noise(l+e,c+e)*.5+.5)*255}const a=new Os(s,e,e,Xn,Mn);return a.wrapS=Jn,a.wrapT=Jn,a.needsUpdate=!0,a}}fi.OUTPUT={Off:-1,Default:0,Diffuse:1,Depth:2,Normal:3,AO:4,Denoise:5};const Ja=new N;function zn(i,e,t,n,s,a){const r=2*Math.PI*s/4,o=Math.max(a-2*s,0),l=Math.PI/4;Ja.copy(e),Ja[n]=0,Ja.normalize();const c=.5*r/(r+o),h=1-Ja.angleTo(i)/l;return Math.sign(Ja[t])===1?h*c:o/(r+o)+c+c*(1-h)}class Pl extends ri{constructor(e=1,t=1,n=1,s=2,a=.1){const r=s*2+1;if(a=Math.min(e/2,t/2,n/2,a),super(1,1,1,r,r,r),this.type="RoundedBoxGeometry",this.parameters={width:e,height:t,depth:n,segments:s,radius:a},r===1)return;const o=this.toNonIndexed();this.index=null,this.attributes.position=o.attributes.position,this.attributes.normal=o.attributes.normal,this.attributes.uv=o.attributes.uv;const l=new N,c=new N,h=new N(e,t,n).divideScalar(2).subScalar(a),d=this.attributes.position.array,u=this.attributes.normal.array,f=this.attributes.uv.array,g=d.length/6,b=new N,m=.5/r;for(let p=0,x=0;p<d.length;p+=3,x+=2)switch(l.fromArray(d,p),c.copy(l),c.x-=Math.sign(c.x)*m,c.y-=Math.sign(c.y)*m,c.z-=Math.sign(c.z)*m,c.normalize(),d[p+0]=h.x*Math.sign(l.x)+c.x*a,d[p+1]=h.y*Math.sign(l.y)+c.y*a,d[p+2]=h.z*Math.sign(l.z)+c.z*a,u[p+0]=c.x,u[p+1]=c.y,u[p+2]=c.z,Math.floor(p/g)){case 0:b.set(1,0,0),f[x+0]=zn(b,c,"z","y",a,n),f[x+1]=1-zn(b,c,"y","z",a,t);break;case 1:b.set(-1,0,0),f[x+0]=1-zn(b,c,"z","y",a,n),f[x+1]=1-zn(b,c,"y","z",a,t);break;case 2:b.set(0,1,0),f[x+0]=1-zn(b,c,"x","z",a,e),f[x+1]=zn(b,c,"z","x",a,n);break;case 3:b.set(0,-1,0),f[x+0]=1-zn(b,c,"x","z",a,e),f[x+1]=1-zn(b,c,"z","x",a,n);break;case 4:b.set(0,0,1),f[x+0]=1-zn(b,c,"x","y",a,e),f[x+1]=1-zn(b,c,"y","x",a,t);break;case 5:b.set(0,0,-1),f[x+0]=zn(b,c,"x","y",a,e),f[x+1]=1-zn(b,c,"y","x",a,t);break}}static fromJSON(e){return new Pl(e.width,e.height,e.depth,e.segments,e.radius)}}function cM(i,e,t,n){const s=new jn;s.position.copy(i),s.rotation.y=e;const a=new Ie("#52789d"),r=new it(new Md(31,32,16),new It({side:fn,depthWrite:!1,toneMapped:!1,uniforms:{horizon:{value:a},zenith:{value:new Ie("#081e49")}},vertexShader:`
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
      }`}));s.add(r);const o=document.createElement("canvas");o.width=o.height=128;const l=o.getContext("2d");l.fillStyle="#486485",l.fillRect(0,0,128,128),l.fillStyle="#304966",l.fillRect(0,0,64,64),l.fillRect(64,64,64,64);const c=new ds(o);c.colorSpace=Lt,c.wrapS=c.wrapT=Jn,c.repeat.setScalar(60),c.anisotropy=4;const h=new it(new Yn(48,48),new un({map:c,roughness:.9}));h.rotation.x=-Math.PI/2,h.position.y=-.72,h.receiveShadow=!0,s.add(h);const d=new it(new Pl(.84,.036,.56,3,.012),new vn({color:"#c9d4dd",roughness:.77}));d.position.y=n-.018,d.castShadow=d.receiveShadow=!0,s.add(d);const u=new un({color:"#526781",roughness:.46,metalness:.34}),f=new wl(.021,.018,.69,16);for(const p of[-.36,.36])for(const x of[-.22,.22]){const y=new it(f,u);y.position.set(p,-.375,x),y.castShadow=!0,s.add(y)}const g=document.createElement("canvas");g.width=g.height=256;const b=g.getContext("2d");for(const[p,x,y,v]of[[25,.32,18,-16],[8,.52,2,-2],[2,.82,0,0]])b.filter="blur("+p+"px)",b.fillStyle="rgba(8,17,31,"+x+")",b.beginPath(),b.roundRect(64+y,64+v,128,128,15),b.fill();const m=new it(new Yn(t*2,t*2),new Kn({map:new ds(g),transparent:!0,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-1,polygonOffsetUnits:-1}));return m.rotation.x=-Math.PI/2,m.position.y=n+2e-4,s.add(m),{group:s,fog:new vd(a,2.2,12)}}const hM="home-office-morning",dM="#cfc6b8",uM="#e9e2d6",fM="#ffe0b8",pM=16,mM=1,ts={id:hM,sky:dM,wall:uM,sun:fM,sunlight:pM,exposure:mM},br=(i,e=.65,t=0)=>new vn({color:i,roughness:e,metalness:t});function Ur(i,e,t,n,s,a){const r=new it(e,t);return r.position.set(n,s,a),r.castShadow=r.receiveShadow=!0,i.add(r),r}function aa(i,e,t,n,s,a,r,o,l=0){return Ur(i,l?new Pl(t,n,s,2,l):new ri(t,n,s),e,a,r,o)}function yc(i,e,t,n){const s=document.createElement("canvas");s.width=s.height=128;const a=s.getContext("2d");a.filter="blur(7px)",a.fillStyle="black",a.beginPath(),a.roundRect(21,21,86,86,n?43:7),a.fill();const r=new Kn({map:new ds(s),transparent:!0,opacity:.46,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}),o=Ur(i,new Yn(e*1.5,t*1.5),r,0,6e-4,0);o.rotation.x=-Math.PI/2,o.castShadow=o.receiveShadow=!1}function gM(i,e){function t(c,h,d,u,f,g=0){const b=i.getObjectByName(c+"_prop");return b.position.set(h,d,u),b.scale.setScalar(f),b.rotation.y=g,b}i.traverse(c=>{if(c instanceof it&&(c.castShadow=c.receiveShadow=!0,c.material.name==="classic_laptop_screen")){const h=c.geometry.getAttribute("position"),d=new kn().setFromBufferAttribute(h),u=new Tn(new Float32Array(h.count*2),2),f=new N;for(let g=0;g<h.count;g++)d.getParameter(f.fromBufferAttribute(h,g),f),u.setXY(g,f.x,f.y);c.geometry.setAttribute("uv",u),c.material=e}});const n=t("wooden_table_02",0,0,0,1),s=new kn().setFromObject(n).getSize(new N);n.scale.set(1.56/s.x,.73/s.y,.76/s.z),n.position.y=-.73;const a=t("potted_plant_04",-.68,0,-.12,1.12);yc(a,.14,.14,!0);const r=t("classic_laptop",-.116,0,-.185,.49,-.25);yc(r,.65,.44,!1),t("dining_chair_02",.28,-.73,.76,1,3.05),t("hanging_picture_frame_02",-.247,.335,-.377,.405),t("binder_notebook",.12,0,.16,1,-.2),t("book_encyclopedia_set_01",.35,0,-.18,1);const o=t("mug",-.19,0,.13,1,-.2),l=new jn;l.position.x=-.015,o.add(l),yc(l,.079,.079,!0),Ur(l,new Ir(.037,48),br("#532912",.2),0,.082,0).rotation.x=-Math.PI/2,Ur(l,new Tl(.034,.037,48),br("#b27b47",.45),0,.0822,0).rotation.x=-Math.PI/2}function Wf(i){const e=document.createElement("canvas");e.width=512,e.height=i?512:320;const t=e.getContext("2d"),n=t.createLinearGradient(0,0,0,e.height);if(n.addColorStop(0,i?"#82b7d7":"#69b9c0"),n.addColorStop(.83,i?"#fff8ea":"#ffca91"),t.fillStyle=n,t.fillRect(0,0,512,e.height),i){t.filter="blur(12px)",t.fillStyle="#fffaf1";for(let a=0;a<10;a++)t.beginPath(),t.ellipse(45*a,365+20*Math.sin(a),50,13+7*Math.cos(a),0,0,2*Math.PI),t.fill();t.filter="blur(2px)";for(let a=0;a<10;a++){const r=448+Math.sin(a*8)*30;t.fillStyle=a%2?"#bad0d6":"#d3dfe3",t.fillRect(a*32,r,30,160),t.fillStyle="#fff5d9";for(let o=0;o<20;o++)(o+3*a)%5<2&&t.fillRect(a*32+o%3*8+4,r+Math.floor(o/3)*12+5,4,5)}}else t.fillStyle="#fff3cf",t.beginPath(),t.arc(118,116,42,0,2*Math.PI),t.fill(),["#7c969a","#456974","#1c394c"].forEach((a,r)=>{t.fillStyle=a,t.beginPath(),t.moveTo(0,320);for(let o=0;o<=512;o++)t.lineTo(o,166+47*r+Math.cos(o/77+r*4)*32+Math.sin(o/32)*9);t.lineTo(512,320),t.fill()});const s=new ds(e);return s.colorSpace=Lt,s}function bM(){const i=document.createElement("canvas");i.width=i.height=256;const e=i.getContext("2d");e.filter="blur(5px)",e.fillStyle="white";for(let t=0;t<2;t++)for(let n=0;n<3;n++)e.fillRect(t*128+4,n*85+4,120,77);return new ds(i)}class _M extends fi{needsDepthTexture=!0;setDepthTexture(e){this.setGBuffer(e)}setSize(e,t){super.setSize(Math.ceil(e/2),Math.ceil(t/2))}}class vM{morningFrame={height:.308,width:.365,offset:.26,centerY:.155};liveFrame={height:.285,width:.245,offset:0,centerY:.166,front:!0};get framing(){return this.live?this.liveFrame:this.morningFrame}hdr;furnished;roomReady=new Promise(e=>{this.furnished=e});scenery=new jn;studio;mount;live=!1;windows=bM();loadingPerson;person;personTime=0;async placePerson(e="type"){if(!await this.roomReady||this.disposed)throw Error("Morning room unavailable");const{morningPerson:t}=await s1(async()=>{const{morningPerson:n}=await import("./person.js?v=c67adaca5bae");return{morningPerson:n}},[],import.meta.url);this.loadingPerson??=t(this.scenery,this.renderer,e,()=>this.disposed);try{return this.person=await this.loadingPerson}catch(n){throw this.loadingPerson=void 0,n}}scene;pickCamera;onHead(e,t,n){const s=this.scene.getObjectByName(n);if(!s)return!1;const a=new Pd;return a.setFromCamera(new Ee(e,t),this.pickCamera),a.intersectObject(s,!0).length>0}renderer;ao;air;bloom;motes=_2();plume=v2();drift=!0;afterDraw;lightStarted=performance.now();head;headBone="";eye=new N;motion=matchMedia("(prefers-reduced-motion: reduce)");lighting;disposed=!1;key=new Ad("#ffdcb0",3.2,0,.2,.25,0);wall=br("#ffffff",.94);floor=br("#a98a68",.7);desk;sky=new Kn({map:Wf(!0)});display=new vn({color:"#141925",roughness:.2,emissive:16777215,emissiveMap:Wf(!1)});loader=new Xm().setMeshoptDecoder(x2);level;fixed;budget=new iM;constructor(e){const t=e.getContext("webgl2",{antialias:!0,alpha:!1,powerPreference:"high-performance"}),n=t?.getExtension("WEBGL_debug_renderer_info"),s=n&&/swiftshader|llvmpipe|software rasterizer/i.test(t.getParameter(n.UNMASKED_RENDERER_WEBGL)),a=new URLSearchParams(location.search).get("quality");this.fixed=a==="low"||a==="medium"||a==="high",this.hdr=!!t?.getExtension("EXT_color_buffer_float")&&a!=="low"&&(!s||this.fixed),this.level=this.hdr?a==="medium"?"medium":"high":"low"}get pixelRatio(){return this.level==="high"?2:this.level==="medium"?1.25:1}furnish(e,t,n,s,a){this.scene=e,this.pickCamera=n,this.renderer=t;const r=()=>{this.drift=!1};t.domElement.addEventListener("pointerdown",r,{once:!0}),t.domElement.addEventListener("wheel",r,{once:!0,passive:!0}),this.sky.map.wrapS=wr,this.desk=new vn({map:s,roughness:.55}),e.add(this.scenery),this.mount=a;const o=aa(this.scenery,this.desk,1.56,.034,.76,0,-.017,0,.006);requestAnimationFrame(()=>requestAnimationFrame(()=>{this.disposed||(this.loader.load("room.glb",({scene:u})=>{this.disposed||(gM(u,this.display),this.scenery.add(u,this.plume),this.furnished(!0),o.visible=!1,t.domElement.dataset.room="ready")},void 0,u=>{this.furnished(!1),t.domElement.dataset.room="fallback",console.warn("Could not load the desk",u)}),new nM().load("daylight.hdr",u=>{if(this.disposed){u.dispose();return}u.mapping=Bo,this.lighting=e.environment=u,e.environmentIntensity=this.hdr?.58:.86,e.environmentRotation.y=2.9,e.remove(d),t.domElement.dataset.environment="daylight"},void 0,()=>{t.domElement.dataset.environment="fallback"}))})),aa(this.scenery,this.floor,12,.04,10,0,-.75,0);const l=br("#ede8de");aa(this.scenery,this.wall,14,6,.04,0,1,-.41).castShadow=!1;const c=-1.21,h=1.32;Ur(this.scenery,new Yn(h,1.45),this.sky,c,.89,-.38).castShadow=!1;for(const u of[-h/2,0,h/2])aa(this.scenery,l,.038,1.48,.055,c+u,.89,-.36);for(const u of[.16,.65,1.14,1.61])aa(this.scenery,l,h+.05,.036,.07,c,u,-.36);aa(this.scenery,l,h+.1,.034,.135,c,.14,-.32,.005),e.fog=null;const d=new Pm(16775405,12886147,1.35);if(e.add(d),Object.assign(this.key.shadow.camera,{near:2,far:10}),Object.assign(this.key.shadow,{bias:-4e-4,normalBias:.02,radius:3}),e.add(this.key,this.key.target),this.scenery.add(this.motes),this.hdr){this.air=new b2(n),this.bloom=new Aa(new Ee(1,1),.04,.6,1.5);const u=this.ao=new _M(e,n,1,1);u.blendIntensity=1,u.updateGtaoMaterial({radius:.08,distanceExponent:1,thickness:1,distanceFallOff:1,scale:1,samples:16}),u.updatePdMaterial({lumaPhi:10,depthPhi:2,normalPhi:3,radius:4,radiusExponent:1,rings:2,samples:16})}this.quality(this.level),this.select(ts.id)}quality(e){this.level=e,this.renderer.domElement.dataset.quality=e,this.renderer.shadowMap.enabled=e!=="low",this.key.castShadow=e!=="low",this.key.shadow.map?.dispose(),this.key.shadow.map=null,this.key.shadow.mapSize.setScalar(e==="high"?2048:1024),this.motes.geometry.setDrawRange(0,e==="high"?250:e==="medium"?80:60),this.ao&&this.air&&this.bloom&&(this.bloom.enabled=e==="high",this.renderer.setEffects(e==="low"?[]:[this.ao,this.air,this.bloom]))}select(e){if(!(e!==ts.id&&e!=="live")){if(this.live=e==="live",this.scenery.visible=!this.live,this.live&&!this.studio){const{base:t,forward:n,width:s,foot:a}=this.mount;this.studio=cM(t,n,s,a),this.scene.add(this.studio.group)}this.studio&&(this.studio.group.visible=this.live),this.scene.fog=this.live&&this.studio?this.studio.fog:null,this.air&&(this.air.enabled=!this.live),this.bloom&&(this.bloom.strength=this.live?.18:.04),this.key.map=this.live?null:this.windows,this.renderer.domElement.dataset.place=e,this.scene.background=new Ie(ts.sky),this.renderer.toneMapping=this.hdr?ad:Sl,this.renderer.toneMappingExposure=ts.exposure,this.sky.color.fromArray([1.18,1.52,1.9]),this.wall.color.set(ts.wall),this.desk.color.set("#b98d63"),this.key.color.set(ts.sun),this.key.intensity=ts.sunlight,this.key.position.set(-2.3,2.3,-2.9),this.key.target.position.set(-.85,0,0),this.key.angle=.14,this.key.penumbra=.2,this.live&&(this.scene.background=new Ie("#c4d0d8"),this.key.color.set("#fff5e8"),this.key.position.set(1.1,2.9,2.3),this.key.target.position.copy(this.mount.base),this.key.angle=.42,this.key.penumbra=.9),this.display.emissiveIntensity=this.hdr?2.2:.96}}render(e,t,n){const s=performance.now();this.live||this.person?.update((s-this.personTime)/1e3),this.personTime=s,this.headBone&&(this.head??=t.getObjectByName(this.headBone));const a=this.motion.matches?0:(s-this.lightStarted)/1e3,r=a%56,l=1-.3*(Pr.smoothstep(r,30,36)-Pr.smoothstep(r,43,49));if(this.key.intensity=this.live?2.1:(this.hdr?ts.sunlight:5)*l,this.air?.focus(n,this.level==="high",this.head,this.live?0:l),this.plume.material.uniforms.seconds.value=a,this.motes.material.uniforms.seconds.value=a,this.sky.map.offset.x=.11*Math.sin(.026*a),this.eye.copy(n.position),!this.live&&this.drift&&a&&n.translateX(.014*Math.sin(.19*a)),e.render(t,n),this.afterDraw?.(e.domElement),n.position.copy(this.eye),n.updateMatrixWorld(),!this.hdr||this.fixed)return;const c=this.budget.sample(s,performance.now()-s,this.level);this.level!==c&&this.quality(c)}dispose(){this.key.shadow.dispose(),this.windows.dispose(),this.furnished(!1),this.disposed=!0,this.lighting?.dispose(),this.ao?.gtaoMaterial.dispose(),this.ao?.blendMaterial.dispose(),this.ao?.dispose(),this.air?.dispose(),this.bloom?.dispose()}}const qf={type:"change"},Nd={type:"start"},Ym={type:"end"},Ao=new Pa,Xf=new Bi,xM=Math.cos(70*Pr.DEG2RAD),Wt=new N,xn=2*Math.PI,mt={NONE:-1,ROTATE:0,DOLLY:1,PAN:2,TOUCH_ROTATE:3,TOUCH_PAN:4,TOUCH_DOLLY_PAN:5,TOUCH_DOLLY_ROTATE:6},Sc=1e-6;class yM extends __{constructor(e,t=null){super(e,t),this.state=mt.NONE,this.target=new N,this.cursor=new N,this.minDistance=0,this.maxDistance=1/0,this.minZoom=0,this.maxZoom=1/0,this.minTargetRadius=0,this.maxTargetRadius=1/0,this.minPolarAngle=0,this.maxPolarAngle=Math.PI,this.minAzimuthAngle=-1/0,this.maxAzimuthAngle=1/0,this.enableDamping=!1,this.dampingFactor=.05,this.enableZoom=!0,this.zoomSpeed=1,this.enableRotate=!0,this.rotateSpeed=1,this.keyRotateSpeed=1,this.enablePan=!0,this.panSpeed=1,this.screenSpacePanning=!0,this.keyPanSpeed=7,this.zoomToCursor=!1,this.autoRotate=!1,this.autoRotateSpeed=2,this.keys={LEFT:"ArrowLeft",UP:"ArrowUp",RIGHT:"ArrowRight",BOTTOM:"ArrowDown"},this.mouseButtons={LEFT:pa.ROTATE,MIDDLE:pa.DOLLY,RIGHT:pa.PAN},this.touches={ONE:ua.ROTATE,TWO:ua.DOLLY_PAN},this.target0=this.target.clone(),this.position0=this.object.position.clone(),this.zoom0=this.object.zoom,this._cursorStyle="auto",this._domElementKeyEvents=null,this._lastPosition=new N,this._lastQuaternion=new Zn,this._lastTargetPosition=new N,this._quat=new Zn().setFromUnitVectors(e.up,new N(0,1,0)),this._quatInverse=this._quat.clone().invert(),this._spherical=new mf,this._sphericalDelta=new mf,this._scale=1,this._panOffset=new N,this._rotateStart=new Ee,this._rotateEnd=new Ee,this._rotateDelta=new Ee,this._panStart=new Ee,this._panEnd=new Ee,this._panDelta=new Ee,this._dollyStart=new Ee,this._dollyEnd=new Ee,this._dollyDelta=new Ee,this._dollyDirection=new N,this._mouse=new Ee,this._performCursorZoom=!1,this._pointers=[],this._pointerPositions={},this._controlActive=!1,this._onPointerMove=MM.bind(this),this._onPointerDown=SM.bind(this),this._onPointerUp=wM.bind(this),this._onContextMenu=DM.bind(this),this._onMouseWheel=AM.bind(this),this._onKeyDown=RM.bind(this),this._onTouchStart=CM.bind(this),this._onTouchMove=PM.bind(this),this._onMouseDown=TM.bind(this),this._onMouseMove=EM.bind(this),this._interceptControlDown=LM.bind(this),this._interceptControlUp=IM.bind(this),this.domElement!==null&&this.connect(this.domElement),this.update()}set cursorStyle(e){this._cursorStyle=e,e==="grab"?this.domElement.style.cursor="grab":this.domElement.style.cursor="auto"}get cursorStyle(){return this._cursorStyle}connect(e){super.connect(e),this.domElement.addEventListener("pointerdown",this._onPointerDown),this.domElement.addEventListener("pointercancel",this._onPointerUp),this.domElement.addEventListener("contextmenu",this._onContextMenu),this.domElement.addEventListener("wheel",this._onMouseWheel,{passive:!1}),this.domElement.ownerDocument.addEventListener("keydown",this._interceptControlDown,{passive:!0,capture:!0}),this.domElement.style.touchAction="none"}disconnect(){this.state=mt.NONE,this.domElement.removeEventListener("pointerdown",this._onPointerDown),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.domElement.removeEventListener("pointercancel",this._onPointerUp),this.domElement.removeEventListener("wheel",this._onMouseWheel),this.domElement.removeEventListener("contextmenu",this._onContextMenu),this.stopListenToKeyEvents(),this.domElement.ownerDocument.removeEventListener("keydown",this._interceptControlDown,{capture:!0}),this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{capture:!0}),this._controlActive=!1,this._pointers.length=0,this._pointerPositions={},this.domElement.style.touchAction="",this.domElement.style.cursor="auto"}dispose(){this.disconnect()}getPolarAngle(){return this._spherical.phi}getAzimuthalAngle(){return this._spherical.theta}getDistance(){return this.object.position.distanceTo(this.target)}listenToKeyEvents(e){e.addEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=e}stopListenToKeyEvents(){this._domElementKeyEvents!==null&&(this._domElementKeyEvents.removeEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=null)}saveState(){this.target0.copy(this.target),this.position0.copy(this.object.position),this.zoom0=this.object.zoom}reset(){this.target.copy(this.target0),this.object.position.copy(this.position0),this.object.zoom=this.zoom0,this.object.updateProjectionMatrix(),this.dispatchEvent(qf),this.update(),this.state=mt.NONE}pan(e,t){this._pan(e,t),this.update()}dollyIn(e){this._dollyIn(e),this.update()}dollyOut(e){this._dollyOut(e),this.update()}rotateLeft(e){this._rotateLeft(e),this.update()}rotateUp(e){this._rotateUp(e),this.update()}update(e=null){const t=this.object.position;Wt.copy(t).sub(this.target),Wt.applyQuaternion(this._quat),this._spherical.setFromVector3(Wt),this.autoRotate&&this.state===mt.NONE&&this._rotateLeft(this._getAutoRotationAngle(e)),this.enableDamping?(this._spherical.theta+=this._sphericalDelta.theta*this.dampingFactor,this._spherical.phi+=this._sphericalDelta.phi*this.dampingFactor):(this._spherical.theta+=this._sphericalDelta.theta,this._spherical.phi+=this._sphericalDelta.phi);let n=this.minAzimuthAngle,s=this.maxAzimuthAngle;isFinite(n)&&isFinite(s)&&(n<-Math.PI?n+=xn:n>Math.PI&&(n-=xn),s<-Math.PI?s+=xn:s>Math.PI&&(s-=xn),n<=s?this._spherical.theta=Math.max(n,Math.min(s,this._spherical.theta)):this._spherical.theta=this._spherical.theta>(n+s)/2?Math.max(n,this._spherical.theta):Math.min(s,this._spherical.theta)),this._spherical.phi=Math.max(this.minPolarAngle,Math.min(this.maxPolarAngle,this._spherical.phi)),this._spherical.makeSafe(),this.enableDamping===!0?this.target.addScaledVector(this._panOffset,this.dampingFactor):this.target.add(this._panOffset),this.target.sub(this.cursor),this.target.clampLength(this.minTargetRadius,this.maxTargetRadius),this.target.add(this.cursor);let a=!1;if(this.zoomToCursor&&this._performCursorZoom||this.object.isOrthographicCamera)this._spherical.radius=this._clampDistance(this._spherical.radius);else{const r=this._spherical.radius;this._spherical.radius=this._clampDistance(this._spherical.radius*this._scale),a=r!=this._spherical.radius}if(Wt.setFromSpherical(this._spherical),Wt.applyQuaternion(this._quatInverse),t.copy(this.target).add(Wt),this.object.lookAt(this.target),this.enableDamping===!0?(this._sphericalDelta.theta*=1-this.dampingFactor,this._sphericalDelta.phi*=1-this.dampingFactor,this._panOffset.multiplyScalar(1-this.dampingFactor)):(this._sphericalDelta.set(0,0,0),this._panOffset.set(0,0,0)),this.zoomToCursor&&this._performCursorZoom){let r=null;if(this.object.isPerspectiveCamera){const o=Wt.length();r=this._clampDistance(o*this._scale);const l=o-r;this.object.position.addScaledVector(this._dollyDirection,l),this.object.updateMatrixWorld(),a=!!l}else if(this.object.isOrthographicCamera){const o=new N(this._mouse.x,this._mouse.y,0);o.unproject(this.object);const l=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),this.object.updateProjectionMatrix(),a=l!==this.object.zoom;const c=new N(this._mouse.x,this._mouse.y,0);c.unproject(this.object),this.object.position.sub(c).add(o),this.object.updateMatrixWorld(),r=Wt.length()}else console.warn("WARNING: OrbitControls.js encountered an unknown camera type - zoom to cursor disabled."),this.zoomToCursor=!1;r!==null&&(this.screenSpacePanning?this.target.set(0,0,-1).transformDirection(this.object.matrix).multiplyScalar(r).add(this.object.position):(Ao.origin.copy(this.object.position),Ao.direction.set(0,0,-1).transformDirection(this.object.matrix),Math.abs(this.object.up.dot(Ao.direction))<xM?this.object.lookAt(this.target):(Xf.setFromNormalAndCoplanarPoint(this.object.up,this.target),Ao.intersectPlane(Xf,this.target))))}else if(this.object.isOrthographicCamera){const r=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),r!==this.object.zoom&&(this.object.updateProjectionMatrix(),a=!0)}return this._scale=1,this._performCursorZoom=!1,a||this._lastPosition.distanceToSquared(this.object.position)>Sc||8*(1-this._lastQuaternion.dot(this.object.quaternion))>Sc||this._lastTargetPosition.distanceToSquared(this.target)>Sc?(this.dispatchEvent(qf),this._lastPosition.copy(this.object.position),this._lastQuaternion.copy(this.object.quaternion),this._lastTargetPosition.copy(this.target),!0):!1}_getAutoRotationAngle(e){return e!==null?xn/60*this.autoRotateSpeed*e:xn/60/60*this.autoRotateSpeed}_getZoomScale(e){const t=Math.abs(e*.01);return Math.pow(.95,this.zoomSpeed*t)}_rotateLeft(e){this._sphericalDelta.theta-=e}_rotateUp(e){this._sphericalDelta.phi-=e}_panLeft(e,t){Wt.setFromMatrixColumn(t,0),Wt.multiplyScalar(-e),this._panOffset.add(Wt)}_panUp(e,t){this.screenSpacePanning===!0?Wt.setFromMatrixColumn(t,1):(Wt.setFromMatrixColumn(t,0),Wt.crossVectors(this.object.up,Wt)),Wt.multiplyScalar(e),this._panOffset.add(Wt)}_pan(e,t){const n=this.domElement;if(this.object.isPerspectiveCamera){const s=this.object.position;Wt.copy(s).sub(this.target);let a=Wt.length();a*=Math.tan(this.object.fov/2*Math.PI/180),this._panLeft(2*e*a/n.clientHeight,this.object.matrix),this._panUp(2*t*a/n.clientHeight,this.object.matrix)}else this.object.isOrthographicCamera?(this._panLeft(e*(this.object.right-this.object.left)/this.object.zoom/n.clientWidth,this.object.matrix),this._panUp(t*(this.object.top-this.object.bottom)/this.object.zoom/n.clientHeight,this.object.matrix)):(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - pan disabled."),this.enablePan=!1)}_dollyOut(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale/=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_dollyIn(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale*=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_updateZoomParameters(e,t){if(!this.zoomToCursor)return;this._performCursorZoom=!0;const n=this.domElement.getBoundingClientRect(),s=e-n.left,a=t-n.top,r=n.width,o=n.height;this._mouse.x=s/r*2-1,this._mouse.y=-(a/o)*2+1,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()}_clampDistance(e){return Math.max(this.minDistance,Math.min(this.maxDistance,e))}_handleMouseDownRotate(e){this._rotateStart.set(e.clientX,e.clientY)}_handleMouseDownDolly(e){this._updateZoomParameters(e.clientX,e.clientY),this._dollyStart.set(e.clientX,e.clientY)}_handleMouseDownPan(e){this._panStart.set(e.clientX,e.clientY)}_handleMouseMoveRotate(e){this._rotateEnd.set(e.clientX,e.clientY),this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(xn*this._rotateDelta.x/t.clientHeight),this._rotateUp(xn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd),this.update()}_handleMouseMoveDolly(e){this._dollyEnd.set(e.clientX,e.clientY),this._dollyDelta.subVectors(this._dollyEnd,this._dollyStart),this._dollyDelta.y>0?this._dollyOut(this._getZoomScale(this._dollyDelta.y)):this._dollyDelta.y<0&&this._dollyIn(this._getZoomScale(this._dollyDelta.y)),this._dollyStart.copy(this._dollyEnd),this.zoomToCursor&&(this._performCursorZoom=!0,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()),this.update()}_handleMouseMovePan(e){this._panEnd.set(e.clientX,e.clientY),this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd),this.update()}_handleMouseWheel(e){this._updateZoomParameters(e.clientX,e.clientY),e.deltaY<0?this._dollyIn(this._getZoomScale(e.deltaY)):e.deltaY>0&&this._dollyOut(this._getZoomScale(e.deltaY)),this.update()}_handleKeyDown(e){let t=!1;switch(e.code){case this.keys.UP:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(xn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,this.keyPanSpeed),t=!0;break;case this.keys.BOTTOM:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(-xn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,-this.keyPanSpeed),t=!0;break;case this.keys.LEFT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(xn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(this.keyPanSpeed,0),t=!0;break;case this.keys.RIGHT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(-xn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(-this.keyPanSpeed,0),t=!0;break}t&&(e.preventDefault(),this.update())}_handleTouchStartRotate(e){if(this._pointers.length===1)this._rotateStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._rotateStart.set(n,s)}}_handleTouchStartPan(e){if(this._pointers.length===1)this._panStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panStart.set(n,s)}}_handleTouchStartDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,a=Math.sqrt(n*n+s*s);this._dollyStart.set(0,a)}_handleTouchStartDollyPan(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enablePan&&this._handleTouchStartPan(e)}_handleTouchStartDollyRotate(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enableRotate&&this._handleTouchStartRotate(e)}_handleTouchMoveRotate(e){if(this._pointers.length==1)this._rotateEnd.set(e.pageX,e.pageY);else{const n=this._getSecondPointerPosition(e),s=.5*(e.pageX+n.x),a=.5*(e.pageY+n.y);this._rotateEnd.set(s,a)}this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(xn*this._rotateDelta.x/t.clientHeight),this._rotateUp(xn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd)}_handleTouchMovePan(e){if(this._pointers.length===1)this._panEnd.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panEnd.set(n,s)}this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd)}_handleTouchMoveDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,a=Math.sqrt(n*n+s*s);this._dollyEnd.set(0,a),this._dollyDelta.set(0,Math.pow(this._dollyEnd.y/this._dollyStart.y,this.zoomSpeed)),this._dollyOut(this._dollyDelta.y),this._dollyStart.copy(this._dollyEnd);const r=(e.pageX+t.x)*.5,o=(e.pageY+t.y)*.5;this._updateZoomParameters(r,o)}_handleTouchMoveDollyPan(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enablePan&&this._handleTouchMovePan(e)}_handleTouchMoveDollyRotate(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enableRotate&&this._handleTouchMoveRotate(e)}_addPointer(e){this._pointers.push(e.pointerId)}_removePointer(e){delete this._pointerPositions[e.pointerId];for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId){this._pointers.splice(t,1);return}}_isTrackingPointer(e){for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId)return!0;return!1}_trackPointer(e){let t=this._pointerPositions[e.pointerId];t===void 0&&(t=new Ee,this._pointerPositions[e.pointerId]=t),t.set(e.pageX,e.pageY)}_getSecondPointerPosition(e){const t=e.pointerId===this._pointers[0]?this._pointers[1]:this._pointers[0];return this._pointerPositions[t]}_customWheelEvent(e){const t=e.deltaMode,n={clientX:e.clientX,clientY:e.clientY,deltaY:e.deltaY};switch(t){case 1:n.deltaY*=16;break;case 2:n.deltaY*=100;break}return e.ctrlKey&&!this._controlActive&&(n.deltaY*=10),n}}function SM(i){this.enabled!==!1&&(this._pointers.length===0&&(this.domElement.setPointerCapture(i.pointerId),this.domElement.ownerDocument.addEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.addEventListener("pointerup",this._onPointerUp)),!this._isTrackingPointer(i)&&(this._addPointer(i),i.pointerType==="touch"?this._onTouchStart(i):this._onMouseDown(i),this._cursorStyle==="grab"&&(this.domElement.style.cursor="grabbing")))}function MM(i){this.enabled!==!1&&(i.pointerType==="touch"?this._onTouchMove(i):this._onMouseMove(i))}function wM(i){switch(this._removePointer(i),this._pointers.length){case 0:this.domElement.releasePointerCapture(i.pointerId),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.dispatchEvent(Ym),this.state=mt.NONE,this._cursorStyle==="grab"&&(this.domElement.style.cursor="grab");break;case 1:const e=this._pointers[0],t=this._pointerPositions[e];this._onTouchStart({pointerId:e,pageX:t.x,pageY:t.y});break}}function TM(i){let e;switch(i.button){case 0:e=this.mouseButtons.LEFT;break;case 1:e=this.mouseButtons.MIDDLE;break;case 2:e=this.mouseButtons.RIGHT;break;default:e=-1}switch(e){case pa.DOLLY:if(this.enableZoom===!1)return;this._handleMouseDownDolly(i),this.state=mt.DOLLY;break;case pa.ROTATE:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=mt.PAN}else{if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=mt.ROTATE}break;case pa.PAN:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=mt.ROTATE}else{if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=mt.PAN}break;default:this.state=mt.NONE}this.state!==mt.NONE&&this.dispatchEvent(Nd)}function EM(i){switch(this.state){case mt.ROTATE:if(this.enableRotate===!1)return;this._handleMouseMoveRotate(i);break;case mt.DOLLY:if(this.enableZoom===!1)return;this._handleMouseMoveDolly(i);break;case mt.PAN:if(this.enablePan===!1)return;this._handleMouseMovePan(i);break}}function AM(i){this.enabled===!1||this.enableZoom===!1||this.state!==mt.NONE||(i.preventDefault(),this.dispatchEvent(Nd),this._handleMouseWheel(this._customWheelEvent(i)),this.dispatchEvent(Ym))}function RM(i){this.enabled!==!1&&this._handleKeyDown(i)}function CM(i){switch(this._trackPointer(i),this._pointers.length){case 1:switch(this.touches.ONE){case ua.ROTATE:if(this.enableRotate===!1){this.state=mt.NONE;break}this._handleTouchStartRotate(i),this.state=mt.TOUCH_ROTATE;break;case ua.PAN:if(this.enablePan===!1){this.state=mt.NONE;break}this._handleTouchStartPan(i),this.state=mt.TOUCH_PAN;break;default:this.state=mt.NONE}break;case 2:switch(this.touches.TWO){case ua.DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchStartDollyPan(i),this.state=mt.TOUCH_DOLLY_PAN;break;case ua.DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchStartDollyRotate(i),this.state=mt.TOUCH_DOLLY_ROTATE;break;default:this.state=mt.NONE}break;default:this.state=mt.NONE}this.state!==mt.NONE&&this.dispatchEvent(Nd)}function PM(i){switch(this._trackPointer(i),this.state){case mt.TOUCH_ROTATE:if(this.enableRotate===!1)return;this._handleTouchMoveRotate(i),this.update();break;case mt.TOUCH_PAN:if(this.enablePan===!1)return;this._handleTouchMovePan(i),this.update();break;case mt.TOUCH_DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchMoveDollyPan(i),this.update();break;case mt.TOUCH_DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchMoveDollyRotate(i),this.update();break;default:this.state=mt.NONE}}function DM(i){this.enabled!==!1&&i.preventDefault()}function LM(i){i.key==="Control"&&(this._controlActive=!0,this.domElement.ownerDocument.addEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}function IM(i){i.key==="Control"&&(this._controlActive=!1,this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}const Ps=["pitch","roll","yaw","shoulder","elbow"],Oi=[0,0,0,0,0],kh=360/4096,Jm=[-1,1,1,1,1],Zm=i=>i.map((e,t)=>e===0?0:e*Jm[t]*kh),NM={low:[398,1032,1075,884,850],high:[1016,998,1127,378,378]},jf=i=>Math.floor(i*10)/10;function FM(i){const e={};return Ps.forEach((t,n)=>{const s=jf(i.low[n]*kh),a=jf(i.high[n]*kh);e[t]=Jm[n]>0?[-s,a]:[-a,s]}),e}FM(NM);const Qm=[1900,2044,2015,2639,2570],tn=32,Bh={t:0,color:"#ffd9a8",effect:"solid",speed:1},UM=i=>{const e=/^#?([0-9a-f]{6})$/i.exec(i.trim());if(!e)return[1,.85,.66];const t=parseInt(e[1],16);return[(t>>16&255)/255,(t>>8&255)/255,(t&255)/255]},OM=(i,e,t)=>{const n=Math.floor(i*6),s=i*6-n,a=t*(1-e),r=t*(1-s*e),o=t*(1-(1-s)*e);return[[t,o,a],[r,t,a],[a,t,o],[a,r,t],[o,a,t],[t,a,r]][(n%6+6)%6]},Mc=(i,e)=>{const t=Math.sin(i*127.1+e*311.7)*43758.5453;return t-Math.floor(t)},kM=(i,e)=>{const t=Math.floor(e),n=e-t,s=n*n*(3-2*n);return Mc(i,t)+(Mc(i,t+1)-Mc(i,t))*s};function dl(i,e,t){const[n,s,a]=UM(i.color),r=Math.max(.05,i.speed||1),o=Math.max(0,e);for(let l=0;l<tn;l+=1){let c=1,h=n,d=s,u=a;switch(i.effect){case"off":c=0;break;case"solid":break;case"breathing":c=Math.sin(Math.PI*(o/(3/r)%1));break;case"candle":c=.8+.2*kM(l,o*(1.2+2*r));break;case"blink":c=Math.floor(o*r*6)%2===0?1:0;break;case"flash":{const f=.15/r,g=f+.1/r;c=o>=3*g||o%g<f?1:0;break}case"pulse":{const f=o/(.04/r)%tn,g=Math.max(2,tn/6),b=Math.abs(l-f),m=Math.min(b,tn-b);c=Math.max(0,1-m/g);break}case"rainbow":[h,d,u]=OM((o*r/3+l/tn)%1,1,1);break}t[l*3]=h*c,t[l*3+1]=d*c,t[l*3+2]=u*c}}function BM(i,e,t,n){let s=0;for(let o=0;o<i.length;o+=1)i[o].t<=e&&(s=o);const a=i[s]||Bh;dl(a,e-a.t,t);const r=(e-a.t)/.25;if(s>0&&r<1){const o=i[s-1];dl(o,e-o.t,n);for(let l=0;l<t.length;l+=1)t[l]=n[l]+(t[l]-n[l])*r}}const zM={step_ms:52,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-6,0,0,5,13],[-13,0,0,11,27],[-21,0,0,19,43],[-36,0,0,37,75],[-40,0,0,42,83],[-42,0,0,45,87],[-44,0,0,47,90],[-45,0,0,49,91],[-45,0,0,49,92],[-45,0,0,50,92],[-45,0,0,51,92],[-45,0,0,51,92],[-45,0,0,50,92],[-36,0,0,37,75],[-27,0,0,25,56],[-15,0,0,10,34],[-3,0,0,-4,9],[10,0,0,-18,-17],[22,0,0,-30,-42],[33,0,0,-39,-66],[50,0,0,-51,-103],[55,0,0,-55,-114],[58,0,0,-60,-119],[61,0,0,-71,-120],[62,0,0,-77,-120],[63,0,0,-82,-120],[65,0,0,-90,-120],[65,0,0,-91,-120],[65,0,0,-92,-120],[65,0,0,-93,-120],[55,0,0,-81,-101],[45,0,0,-67,-82],[33,0,0,-50,-61],[10,0,0,-16,-19],[3,0,0,-5,-5],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},GM={step_ms:51,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-2,0,0],[0,0,-11,-1,0],[0,0,-21,-2,0],[0,1,-31,-2,-1],[0,1,-40,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-37,-2,-1],[0,1,-35,-2,-1],[0,1,-28,-2,-1],[-1,1,-9,-1,0],[-1,3,4,0,0],[-1,6,21,2,1],[-2,13,50,7,2],[-3,22,62,9,3],[-5,37,66,10,3],[-8,69,74,12,3],[-14,100,77,13,4],[-27,118,77,13,4],[-41,130,77,13,4],[-46,137,77,13,4],[-49,130,77,13,4],[-50,116,74,12,3],[-49,100,66,10,3],[-45,82,61,9,3],[-36,63,48,7,2],[-22,43,19,2,1],[-12,23,-2,-1,0],[-4,3,-24,-2,-1],[3,-18,-55,-3,-1],[7,-38,-74,-2,-1],[9,-57,-81,-2,-1],[4,-77,-83,-2,-1],[-14,-95,-87,-2,-1],[-21,-111,-87,-2,-1],[-22,-125,-87,-2,-1],[-20,-132,-86,-2,-1],[-17,-126,-85,-2,-1],[-14,-118,-79,-2,-1],[-10,-106,-58,-3,-1],[-6,-92,-41,-2,-1],[-2,-64,-16,-1,0],[0,3,25,3,1],[-3,69,46,6,2],[-8,97,52,7,2],[-14,112,53,7,2],[-20,123,54,8,2],[-25,132,54,8,2],[-29,137,54,8,2],[-27,132,51,7,2],[-23,123,50,7,2],[-19,110,46,6,2],[-11,86,35,4,1],[-5,52,28,3,1],[-2,26,16,2,0],[-1,3,-11,-1,0],[-1,-21,-30,-2,-1],[-3,-47,-38,-2,-1],[-9,-81,-42,-2,-1],[-16,-105,-48,-3,-1],[-20,-118,-50,-3,-1],[-23,-127,-51,-3,-1],[-25,-132,-51,-3,-1],[-23,-126,-51,-3,-1],[-21,-116,-49,-3,-1],[-18,-104,-38,-2,-1],[-14,-92,-13,-1,0],[-10,-79,-3,0,0],[-6,-66,-1,0,0],[-1,-52,0,0,0],[2,-39,0,0,0],[4,-27,0,0,0],[5,-15,0,0,0],[5,-5,0,0,0],[5,0,0,0,0],[4,0,0,0,0],[4,0,0,0,0],[3,0,0,0,0],[2,0,0,0,0],[1,0,0,0,0],[1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},HM={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,0,-1],[-1,0,0,-1,-1],[-2,-1,0,-1,-2],[-3,-1,0,-2,-4],[-5,-2,0,-3,-7],[-8,-2,1,-4,-10],[-12,-4,1,-6,-15],[-18,-5,2,-9,-21],[-24,-7,2,-12,-29],[-33,-9,3,-15,-39],[-45,-12,3,-19,-52],[-60,-16,4,-23,-68],[-76,-19,5,-27,-83],[-89,-22,5,-28,-96],[-101,-24,6,-29,-106],[-109,-26,6,-29,-114],[-101,-27,6,-30,-112],[-101,-28,6,-30,-113],[-99,-29,6,-30,-114],[-98,-29,6,-30,-114],[-97,-29,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-96,-30,6,-30,-114],[-96,-30,6,-30,-114],[-97,-30,6,-30,-114],[-99,-30,6,-28,-114],[-101,-30,6,-26,-114],[-106,-29,6,-23,-114],[-111,-29,6,-19,-113],[-115,-29,6,-13,-110],[-123,-28,6,-4,-107],[-118,-27,6,6,-96],[-112,-26,5,18,-81],[-105,-24,5,33,-62],[-98,-22,4,53,-39],[-91,-19,3,76,-11],[-85,-16,2,104,21],[-81,-12,1,129,49],[-79,-9,0,149,73],[-78,-6,-1,167,93],[-78,-4,-1,181,108],[-78,-2,-2,192,121],[-78,0,-2,201,131],[-78,1,-3,208,138],[-78,2,-3,212,144],[-78,2,-3,216,147],[-78,3,-3,218,150],[-78,3,-3,219,151],[-79,3,-3,220,152],[-79,3,-3,220,152],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-78,3,-3,221,153],[-78,3,-3,220,152],[-78,3,-3,220,152],[-78,3,-3,219,151],[-77,3,-3,217,150],[-76,3,-3,214,148],[-75,3,-3,211,145],[-73,3,-3,206,140],[-71,3,-3,199,135],[-68,3,-3,190,128],[-64,3,-3,179,119],[-59,3,-3,165,109],[-53,2,-3,149,97],[-46,2,-3,129,82],[-38,2,-2,106,66],[-30,1,-2,83,51],[-23,1,-2,64,38],[-17,1,-1,49,29],[-13,1,-1,36,21],[-9,0,-1,26,15],[-7,0,-1,19,11],[-5,0,0,13,7],[-3,0,0,8,5],[-2,0,0,5,3],[-1,0,0,3,2],[-1,0,0,2,1],[0,0,0,1,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},VM={step_ms:55,frames:[[0,0,0,0,0],[-20,0,0,-7,0],[-39,0,0,-51,7],[-68,1,0,-90,20],[-103,2,0,-96,22],[-126,3,0,-96,22],[-134,3,0,-96,22],[-128,3,0,-96,22],[-110,2,0,-96,22],[-81,2,0,-96,22],[-44,1,0,-95,20],[-16,0,0,-93,17],[-2,0,0,-89,12],[-3,0,0,-82,2],[-10,0,0,-82,2],[-32,0,0,-83,2],[-69,1,0,-84,3],[-103,2,0,-89,6],[-117,2,0,-101,16],[-125,3,0,-101,16],[-121,3,0,-101,16],[-111,2,0,-101,16],[-95,2,0,-101,16],[-71,1,0,-101,16],[-43,1,0,-101,16],[-20,0,0,-101,16],[-3,0,0,-101,16],[7,0,0,-101,16],[10,0,0,-101,16],[0,0,0,-101,16],[-29,1,0,-101,16],[-72,1,0,-101,16],[-102,2,0,-101,16],[-111,2,0,-101,16],[-104,2,0,-101,17],[-84,2,0,-101,17],[-50,1,0,-102,17],[-16,0,0,-102,18],[5,0,0,-103,18],[12,0,0,-103,19],[8,0,0,-104,20],[-5,0,0,-105,21],[-28,1,0,-106,22],[-57,1,0,-107,24],[-80,2,0,-108,25],[-92,2,0,-109,28],[-95,2,0,-111,30],[-86,2,0,-111,30],[-59,1,0,-111,30],[-17,1,0,-111,30],[10,0,0,-110,29],[18,0,0,-109,27],[9,0,0,-106,23],[-12,0,0,-100,15],[-49,1,0,-87,1],[-76,1,0,-87,1],[-92,2,0,-88,1],[-97,2,0,-88,3],[-89,2,0,-90,8],[-67,1,0,-96,22],[-42,1,0,-96,22],[-11,0,0,-96,22],[14,0,0,-96,22],[28,0,0,-96,22],[33,0,0,-96,22],[29,0,0,-96,22],[15,0,0,-95,22],[-7,0,0,-95,22],[-30,1,0,-94,21],[-44,1,0,-93,21],[-50,1,0,-90,20],[-49,1,0,-87,19],[-43,1,0,-83,17],[-31,0,0,-77,15],[-14,0,0,-69,12],[2,0,0,-58,9],[10,0,0,-44,6],[9,0,0,-25,2],[1,0,0,0,0],[0,0,0,0,0]]},WM={step_ms:50,frames:[[0,0,0,0,0],[4,0,1,7,29],[8,0,2,17,59],[11,1,1,21,76],[15,1,0,22,80],[19,1,-1,25,80],[22,2,-2,29,79],[24,2,-2,32,79],[26,2,-3,34,78],[28,3,-4,35,77],[31,3,-5,37,74],[35,3,-5,38,70],[38,3,-6,38,68],[41,4,-6,38,68],[45,4,-6,37,69],[48,4,-6,36,71],[52,4,-6,34,74],[55,4,-7,33,75],[59,4,-7,32,74],[63,4,-7,32,72],[65,4,-8,33,71],[67,5,-8,33,68],[70,5,-9,35,64],[73,5,-10,36,58],[77,6,-11,39,50],[81,6,-12,42,41],[84,7,-13,45,30],[87,8,-14,48,19],[91,9,-16,51,6],[94,10,-17,55,-9],[97,11,-19,58,-23],[99,12,-21,61,-36],[101,13,-23,62,-48],[103,14,-25,64,-59],[105,14,-27,65,-68],[105,15,-27,66,-73],[106,15,-28,66,-77],[107,16,-29,67,-84],[108,17,-32,69,-96],[107,18,-34,70,-103],[106,18,-35,71,-107],[104,19,-36,73,-109],[102,19,-36,75,-113],[99,19,-36,78,-118],[96,18,-36,81,-126],[92,18,-36,85,-134],[88,18,-36,89,-145],[84,18,-36,94,-156],[79,17,-34,98,-165],[75,16,-32,102,-173],[71,15,-29,105,-180],[67,13,-25,108,-184],[64,11,-20,110,-187],[61,9,-15,112,-190],[59,8,-11,114,-191],[57,7,-8,115,-193],[56,6,-5,115,-194],[56,5,-4,115,-195],[56,5,-3,115,-196],[56,5,-3,115,-197],[56,4,-1,114,-197],[56,3,2,114,-198],[57,2,7,113,-198],[57,0,12,112,-198],[57,-2,17,111,-198],[58,-3,20,110,-197],[58,-3,22,109,-196],[59,-4,22,108,-196],[59,-4,23,108,-195],[60,-4,23,107,-194],[61,-4,24,107,-193],[61,-5,25,106,-191],[62,-5,26,105,-189],[63,-6,27,104,-188],[64,-6,29,103,-186],[64,-7,31,102,-184],[65,-8,33,101,-182],[66,-9,36,100,-180],[66,-10,39,98,-179],[67,-11,41,97,-178],[67,-12,43,96,-177],[68,-12,45,95,-176],[68,-13,46,95,-175],[68,-13,47,94,-175],[69,-14,48,94,-174],[69,-14,49,93,-173],[69,-14,49,93,-172],[69,-14,49,93,-170],[69,-14,49,93,-169],[69,-14,49,93,-167],[68,-14,49,93,-165],[68,-14,48,94,-163],[68,-13,47,94,-161],[67,-13,47,95,-160],[67,-13,46,95,-159],[66,-12,44,96,-158],[65,-12,43,97,-158],[65,-11,41,98,-158],[64,-10,40,98,-159],[63,-10,39,99,-158],[61,-10,38,100,-154],[59,-9,37,101,-146],[57,-9,36,101,-135],[55,-9,36,100,-124],[53,-9,35,100,-116],[51,-9,35,99,-112],[49,-8,35,100,-111],[47,-8,35,100,-108],[45,-8,33,99,-100],[42,-7,31,96,-86],[39,-6,28,91,-65],[35,-5,24,83,-38],[30,-4,19,71,-3],[25,-2,14,56,14],[21,-1,10,42,27],[17,0,7,30,33],[12,0,5,20,36],[7,1,4,15,34],[2,1,3,13,18],[0,0,0,0,0]]},qM={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,1,1],[-1,0,0,3,3],[-2,0,0,5,5],[-3,0,0,7,8],[-4,0,0,11,11],[-6,0,0,14,15],[-7,0,0,18,20],[-9,0,0,23,24],[-11,0,0,28,30],[-13,0,0,33,36],[-15,0,0,39,42],[-18,0,0,45,48],[-20,0,0,52,55],[-23,0,0,58,63],[-25,0,0,65,70],[-28,0,0,73,78],[-31,0,0,80,87],[-34,0,0,88,95],[-37,0,0,96,104],[-41,0,0,104,113],[-44,0,0,112,123],[-47,0,0,121,132],[-50,0,0,130,142],[-53,0,0,138,152],[-57,0,0,147,162],[-60,0,0,156,172],[-64,0,0,165,183],[-67,0,0,174,193],[-70,1,0,183,203],[-74,1,0,191,214],[-77,1,0,200,224],[-80,1,0,209,234],[-83,1,0,217,244],[-86,1,0,226,254],[-89,1,0,234,264],[-92,1,0,242,273],[-95,1,0,249,282],[-97,1,0,256,291],[-100,1,0,263,299],[-102,1,0,269,306],[-104,1,0,275,313],[-106,1,0,280,320],[-108,1,0,285,325],[-109,1,0,289,330],[-110,1,0,292,334],[-111,1,0,294,336],[-112,1,0,295,338],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,338],[-111,1,0,295,338],[-111,1,0,294,336],[-110,1,0,292,334],[-110,1,0,290,332],[-109,1,0,288,329],[-108,1,0,285,325],[-107,1,0,282,322],[-105,1,0,278,317],[-104,1,0,275,313],[-103,1,0,270,308],[-101,1,0,266,303],[-99,1,0,262,297],[-98,1,0,257,291],[-96,1,0,252,285],[-94,1,0,247,279],[-92,1,0,241,272],[-90,1,0,236,266],[-88,1,0,230,259],[-86,1,0,224,252],[-83,1,0,218,245],[-81,1,0,212,238],[-79,1,0,206,231],[-77,1,0,200,223],[-74,1,0,194,216],[-72,1,0,187,209],[-70,0,0,181,201],[-67,0,0,175,194],[-65,0,0,168,187],[-62,0,0,162,180],[-60,0,0,156,172],[-58,0,0,150,165],[-55,0,0,143,158],[-53,0,0,137,151],[-51,0,0,131,144],[-48,0,0,125,137],[-46,0,0,119,130],[-44,0,0,113,123],[-41,0,0,107,116],[-39,0,0,101,109],[-37,0,0,95,103],[-35,0,0,89,97],[-33,0,0,84,91],[-30,0,0,78,85],[-28,0,0,73,79],[-26,0,0,68,73],[-24,0,0,63,67],[-22,0,0,58,62],[-21,0,0,53,57],[-19,0,0,48,52],[-17,0,0,44,47],[-15,0,0,39,42],[-14,0,0,35,38],[-12,0,0,31,33],[-11,0,0,28,29],[-9,0,0,24,26],[-8,0,0,21,22],[-7,0,0,18,19],[-6,0,0,15,16],[-5,0,0,12,13],[-4,0,0,10,10],[-3,0,0,7,8],[-2,0,0,5,6],[-1,0,0,4,4],[-1,0,0,2,3],[-1,0,0,1,1],[0,0,0,1,1],[0,0,0,0,0],[0,0,0,0,0]]},XM={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,0,-1,0],[0,-1,0,-1,-1],[0,-2,0,-2,-1],[0,-3,0,-3,-1],[0,-4,0,-4,-2],[0,-5,0,-6,-2],[0,-8,0,-9,-3],[0,-11,0,-13,-4],[0,-16,0,-18,-5],[0,-22,0,-26,-7],[1,-31,0,-34,-8],[1,-37,0,-40,-9],[1,-42,0,-44,-10],[1,-45,0,-46,-10],[1,-48,0,-48,-11],[2,-49,0,-50,-11],[2,-50,0,-50,-11],[2,-51,0,-51,-11],[2,-52,0,-51,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-53,0,-52,-10],[3,-53,0,-52,-10],[4,-53,0,-51,-9],[4,-53,0,-51,-7],[4,-53,0,-50,-5],[4,-53,0,-48,-1],[4,-53,0,-46,4],[5,-53,0,-43,12],[5,-53,0,-40,18],[5,-53,0,-39,22],[5,-53,0,-38,24],[5,-53,0,-37,26],[5,-52,0,-36,27],[5,-52,0,-36,27],[5,-52,0,-36,28],[5,-51,0,-35,28],[5,-51,0,-35,28],[5,-50,0,-34,29],[5,-48,0,-33,29],[5,-45,0,-32,29],[5,-41,0,-29,30],[5,-35,0,-26,30],[5,-26,0,-22,31],[5,-12,0,-15,32],[5,7,0,-5,34],[5,20,0,2,36],[5,30,1,7,37],[5,36,1,10,38],[5,40,1,12,38],[5,42,1,14,38],[5,44,1,14,38],[5,45,1,15,38],[5,46,1,15,38],[5,46,1,15,37],[5,47,1,15,36],[4,47,1,15,34],[4,47,1,14,31],[4,47,1,12,27],[4,47,1,10,22],[4,47,1,8,13],[4,47,2,3,1],[4,47,2,-1,-11],[4,47,2,-3,-19],[4,47,2,-5,-25],[4,47,2,-6,-28],[4,47,2,-7,-31],[4,47,3,-8,-33],[4,47,3,-8,-34],[4,46,3,-8,-35],[4,46,3,-8,-35],[4,46,4,-9,-35],[4,46,4,-9,-36],[3,45,4,-9,-36],[3,45,5,-9,-36],[2,44,5,-10,-36],[1,43,5,-10,-37],[0,41,5,-11,-37],[-2,39,5,-11,-37],[-5,36,6,-12,-37],[-8,32,6,-12,-37],[-12,27,6,-12,-37],[-15,20,6,-12,-37],[-20,11,6,-12,-37],[-24,-2,6,-12,-37],[-27,-15,6,-12,-37],[-30,-24,6,-12,-37],[-34,-31,6,-12,-36],[-36,-36,7,-11,-36],[-38,-40,7,-11,-35],[-39,-43,7,-11,-35],[-40,-45,7,-11,-33],[-41,-47,7,-10,-31],[-42,-48,7,-9,-29],[-43,-49,7,-8,-24],[-44,-49,7,-5,-17],[-44,-50,7,-2,-8],[-45,-50,7,1,-1],[-45,-50,7,2,4],[-46,-50,7,4,7],[-46,-51,7,6,9],[-46,-51,7,8,11],[-47,-51,7,11,12],[-47,-51,7,16,14],[-47,-51,6,23,16],[-47,-51,6,28,18],[-47,-51,6,31,19],[-47,-51,6,33,19],[-47,-51,6,34,20],[-47,-51,6,34,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-46,-51,6,35,20],[-46,-51,6,35,20],[-46,-50,6,35,20],[-45,-50,6,35,20],[-45,-50,6,35,20],[-44,-49,6,35,20],[-43,-48,6,35,20],[-42,-47,6,35,20],[-41,-46,6,35,20],[-38,-43,6,35,20],[-35,-40,6,35,20],[-32,-36,6,35,20],[-30,-29,6,35,20],[-27,-20,6,34,20],[-23,-8,6,34,20],[-21,9,6,33,20],[-18,21,6,32,19],[-14,30,6,30,19],[-13,36,6,27,18],[-11,41,6,23,17],[-10,44,7,17,16],[-9,47,7,9,14],[-8,48,8,-3,11],[-8,49,8,-11,9],[-7,50,9,-17,8],[-6,51,9,-21,7],[-6,51,9,-24,6],[-5,52,9,-25,6],[-5,52,9,-27,6],[-5,52,9,-27,6],[-4,52,10,-28,5],[-4,52,10,-28,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,6],[-3,52,10,-29,6],[-3,51,10,-28,8],[-3,51,10,-27,11],[-3,50,9,-25,18],[-3,49,9,-22,24],[-3,48,9,-21,28],[-3,46,9,-20,29],[-3,43,9,-20,30],[-3,39,9,-20,30],[-3,34,8,-20,30],[-3,26,7,-20,30],[-3,19,6,-20,30],[-3,13,5,-20,30],[-3,9,3,-20,30],[-3,7,2,-20,30],[-3,5,2,-20,30],[-4,3,1,-20,30],[-4,2,1,-20,29],[-4,2,0,-19,29],[-4,1,0,-17,27],[-4,1,0,-12,24],[-3,1,0,-6,16],[-3,0,0,-3,7],[-3,0,0,-1,3],[-3,0,0,-1,1],[-2,0,0,0,1],[-2,0,0,0,0],[-2,0,0,0,0],[-1,0,0,0,0],[-1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},jM={step_ms:61,frames:[[0,0,0,0,0],[0,0,1,0,0],[0,0,2,0,0],[-1,0,3,0,-1],[-1,0,4,-1,-2],[-1,0,4,-2,-5],[-2,0,5,-4,-10],[-3,0,5,-8,-18],[-5,0,6,-14,-30],[-8,0,6,-23,-47],[-9,0,7,-35,-71],[-10,0,8,-52,-101],[-11,0,10,-77,-141],[-10,0,15,-115,-190],[-11,0,24,-154,-234],[-13,0,34,-179,-263],[-15,0,42,-195,-284],[-18,0,48,-206,-299],[-21,0,53,-212,-309],[-24,0,56,-217,-316],[-26,0,57,-219,-321],[-27,0,58,-221,-323],[-28,0,58,-222,-325],[-26,0,59,-200,-293],[-24,0,58,-177,-261],[-21,0,57,-155,-228],[-18,0,54,-132,-196],[-15,0,49,-110,-163],[-12,0,42,-88,-131],[-9,0,32,-66,-99],[-6,0,19,-45,-66],[-3,0,8,-23,-33],[0,0,0,0,0]]},KM={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,0,-1],[2,0,1,0,-4],[5,0,3,-1,-7],[8,0,5,-1,-8],[10,0,8,-1,-8],[9,0,12,-1,-10],[-2,0,18,-1,-11],[-23,0,24,-1,-11],[-39,0,31,-1,-11],[-56,0,39,-1,-12],[-58,0,46,-1,-12],[-53,0,52,-1,-12],[-48,0,57,-1,-12],[-44,0,61,-1,-12],[-40,0,65,-1,-12],[-38,0,67,-1,-12],[-36,0,68,-1,-12],[-35,0,69,-1,-12],[-33,0,70,0,-12],[-30,0,71,0,-12],[-25,0,72,1,-12],[-19,0,76,4,-11],[-11,0,82,9,-9],[-1,0,86,12,-7],[14,0,91,17,-5],[37,0,104,30,2],[67,0,118,49,13],[97,0,125,60,20],[127,0,129,68,28],[152,0,136,82,46],[170,0,139,93,69],[173,0,141,100,81],[175,0,141,105,92],[182,0,142,115,110],[187,0,142,122,122],[189,0,141,125,128],[189,0,140,127,131],[190,0,138,130,136],[187,0,136,132,139],[182,0,132,133,140],[175,0,128,133,141],[163,0,122,133,141],[151,0,116,133,142],[135,0,109,133,142],[107,0,101,133,142],[73,0,93,133,142],[51,0,86,133,142],[34,0,80,133,142],[14,0,74,133,142],[0,0,70,133,142],[-7,0,59,121,128],[-11,0,48,108,114],[-14,0,39,95,100],[-14,0,31,82,86],[-14,0,22,70,72],[-13,0,15,56,58],[-10,0,10,42,44],[-5,0,8,28,29],[-3,0,3,14,14],[0,0,0,0,0]]},$M={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,-1,0,1],[-3,0,-1,1,4],[-7,0,-2,2,9],[-12,0,-4,4,17],[-21,0,-5,8,30],[-32,0,-7,15,47],[-46,0,-10,24,70],[-62,0,-12,36,96],[-79,0,-14,50,126],[-97,0,-17,65,156],[-114,0,-21,79,186],[-129,0,-26,93,213],[-142,0,-33,105,236],[-152,0,-41,115,254],[-160,0,-52,123,269],[-167,0,-65,128,279],[-170,0,-79,131,285],[-172,0,-92,132,288],[-172,0,-103,132,287],[-171,0,-113,131,285],[-169,0,-120,128,281],[-165,0,-125,124,273],[-159,0,-128,118,262],[-151,0,-131,109,247],[-142,0,-133,98,228],[-130,0,-135,86,206],[-117,0,-136,72,182],[-105,0,-138,59,159],[-95,0,-139,49,141],[-87,0,-140,40,126],[-81,0,-141,34,114],[-77,0,-142,30,106],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,104],[-76,0,-142,29,105],[-77,0,-141,30,106],[-79,0,-141,31,109],[-82,0,-140,35,116],[-88,0,-138,40,127],[-96,0,-136,48,141],[-106,0,-134,59,160],[-118,0,-132,72,183],[-132,0,-129,87,209],[-145,0,-127,102,235],[-156,0,-124,114,257],[-165,0,-121,124,274],[-172,0,-117,133,288],[-178,0,-111,139,299],[-182,0,-104,145,308],[-185,0,-94,149,315],[-187,0,-81,154,321],[-189,0,-67,158,326],[-190,0,-53,162,331],[-190,0,-40,165,334],[-190,0,-29,168,335],[-189,0,-20,170,335],[-188,0,-13,171,335],[-186,0,-7,170,333],[-184,0,-3,169,331],[-181,0,-1,167,326],[-177,0,1,163,318],[-172,0,3,157,307],[-164,0,4,149,293],[-155,0,5,139,275],[-145,0,7,128,256],[-135,0,8,118,237],[-115,0,8,99,202],[-97,0,8,82,169],[-80,0,7,67,140],[-65,0,7,54,113],[-52,0,6,43,90],[-41,0,5,34,71],[-31,0,4,25,53],[-20,0,3,17,35],[-10,0,1,8,18],[0,0,0,0,0]]},YM={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,-3,2],[3,0,0,-7,3],[5,0,0,-10,4],[8,0,0,-14,5],[12,0,0,-17,5],[15,0,0,-20,4],[18,0,0,-23,4],[20,0,0,-26,3],[22,0,0,-29,1],[24,-1,0,-32,-1],[26,-1,0,-34,-3],[27,-1,0,-37,-6],[29,-1,0,-39,-8],[30,-1,0,-41,-11],[31,-1,0,-43,-15],[32,-1,0,-46,-18],[33,-1,0,-50,-22],[34,-1,0,-53,-26],[35,-1,0,-54,-30],[35,-1,0,-54,-34],[36,-1,0,-55,-39],[36,-1,0,-57,-43],[36,-1,0,-58,-48],[36,-1,0,-59,-53],[35,-1,0,-59,-58],[35,-1,0,-59,-63],[34,0,0,-60,-68],[33,0,0,-60,-74],[32,0,0,-60,-79],[30,0,0,-60,-85],[28,0,0,-59,-90],[25,0,0,-58,-94],[22,0,0,-56,-99],[18,0,0,-54,-105],[12,0,0,-52,-112],[5,0,0,-50,-120],[-4,0,0,-46,-130],[-12,0,0,-43,-142],[-20,0,0,-39,-155],[-27,1,0,-35,-167],[-35,1,0,-30,-179],[-42,1,0,-26,-190],[-50,1,1,-20,-201],[-58,1,1,-15,-211],[-65,1,1,-10,-220],[-73,1,1,-5,-229],[-82,1,1,-1,-237],[-91,1,1,3,-245],[-100,1,1,7,-253],[-112,1,1,10,-262],[-123,1,1,12,-270],[-131,1,1,14,-278],[-137,1,1,16,-286],[-141,1,1,18,-292],[-145,1,1,20,-298],[-148,1,1,22,-303],[-151,1,1,24,-307],[-153,2,1,25,-309],[-154,2,1,26,-312],[-155,2,1,28,-315],[-156,2,1,30,-318],[-157,2,1,32,-321],[-157,2,1,33,-323],[-157,2,1,35,-325],[-156,2,1,37,-327],[-156,2,1,39,-329],[-155,2,1,40,-331],[-154,2,1,42,-332],[-152,2,1,43,-333],[-151,2,1,44,-333],[-149,2,1,46,-333],[-147,2,1,47,-333],[-144,2,1,48,-333],[-141,2,1,48,-332],[-138,2,1,49,-331],[-134,2,1,50,-330],[-129,2,1,51,-329],[-124,2,1,51,-328],[-118,2,1,52,-327],[-111,2,1,53,-326],[-100,2,1,53,-324],[-90,2,1,54,-323],[-82,2,1,54,-322],[-75,2,1,54,-320],[-68,2,1,55,-319],[-62,2,1,54,-316],[-56,2,1,54,-314],[-51,2,1,54,-311],[-45,2,1,53,-309],[-40,3,1,52,-307],[-36,2,1,46,-274],[-33,2,1,40,-242],[-29,2,1,34,-211],[-26,2,1,29,-180],[-22,1,0,23,-149],[-18,1,0,18,-119],[-14,1,0,14,-90],[-10,0,0,9,-60],[-5,0,0,4,-30],[0,0,0,0,0]]},JM={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,1,-3],[-4,0,0,3,-11],[-9,0,0,7,-24],[-17,0,0,13,-42],[-26,0,0,20,-62],[-37,0,0,30,-84],[-49,0,0,41,-107],[-63,0,0,53,-129],[-77,0,0,67,-149],[-92,0,0,82,-167],[-108,0,0,98,-181],[-123,0,0,114,-191],[-137,0,0,131,-197],[-151,0,0,146,-200],[-162,0,0,160,-200],[-173,0,0,172,-198],[-181,0,0,183,-195],[-187,0,0,190,-192],[-190,0,0,195,-190],[-172,0,0,177,-170],[-153,0,0,157,-151],[-134,0,0,138,-132],[-115,0,0,118,-114],[-96,0,0,98,-95],[-77,0,0,79,-76],[-57,0,0,59,-57],[-38,0,0,39,-38],[-19,0,0,20,-19],[0,0,0,0,0]]},ZM={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[1,0,0,0,0],[2,0,1,0,0],[2,0,1,0,0],[4,0,3,0,0],[6,0,4,0,0],[9,0,7,0,0],[16,0,11,0,0],[24,0,17,0,0],[35,0,24,0,0],[56,0,34,0,0],[91,0,46,0,0],[120,0,58,0,0],[144,0,73,0,0],[149,0,87,0,0],[157,0,101,0,0],[163,0,110,0,0],[170,0,119,0,0],[175,0,126,0,0],[179,0,131,0,0],[183,0,134,0,0],[186,0,136,0,0],[188,0,138,0,0],[189,0,139,0,0],[190,0,140,0,0],[190,0,140,0,0],[190,0,141,-1,-1],[187,0,141,-1,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[185,0,141,-2,-2],[184,0,140,-2,-3],[181,0,139,-3,-4],[178,0,137,-4,-4],[174,0,134,-4,-5],[168,0,130,-8,-9],[157,0,125,-15,-18],[148,0,121,-19,-23],[133,0,115,-28,-32],[112,0,109,-48,-50],[103,0,102,-59,-59],[97,0,98,-63,-62],[93,0,93,-68,-64],[92,0,90,-73,-67],[92,0,87,-78,-70],[92,0,85,-80,-71],[79,0,73,-72,-64],[67,0,62,-65,-57],[55,0,51,-57,-50],[44,0,41,-49,-43],[35,0,32,-40,-36],[26,0,24,-32,-28],[18,0,16,-24,-21],[11,0,10,-16,-14],[6,0,5,-8,-7],[0,0,0,0,0]]},QM={step_ms:92,frames:[[0,0,0,0,0],[-3,2,-2,14,55],[-4,3,-2,20,76],[-4,3,-3,26,93],[-3,4,-3,31,105],[-2,4,-3,35,110],[0,5,-4,39,112],[3,5,-4,42,110],[5,5,-4,45,107],[8,5,-4,47,104],[11,6,-4,49,99],[14,6,-3,51,95],[18,6,-3,53,91],[21,6,-3,54,87],[24,6,-3,55,83],[27,7,-3,56,80],[30,7,-3,57,76],[32,7,-3,58,72],[35,7,-3,59,68],[38,7,-3,59,64],[40,7,-3,60,61],[43,8,-3,61,57],[45,8,-3,61,53],[48,8,-3,62,49],[50,8,-3,63,45],[53,8,-3,63,40],[55,8,-3,64,36],[57,9,-3,64,32],[59,9,-3,65,28],[60,9,-3,65,23],[62,9,-3,66,19],[64,9,-2,66,14],[66,9,-2,67,9],[67,9,-2,67,5],[69,9,-2,68,0],[70,9,-2,69,-5],[72,10,-2,69,-10],[73,10,-2,70,-16],[75,10,-2,71,-21],[76,10,-2,72,-26],[78,10,-2,72,-32],[79,10,-2,73,-37],[80,10,-2,74,-43],[82,10,-2,75,-49],[83,10,-2,76,-54],[84,11,-2,77,-60],[85,11,-2,78,-65],[86,11,-2,80,-71],[87,11,-2,81,-76],[89,11,-2,82,-82],[90,11,-2,84,-88],[91,11,-2,85,-92],[91,11,-2,87,-97],[92,11,-2,89,-101],[93,11,-1,90,-106],[94,12,-1,92,-110],[95,12,-1,94,-115],[95,12,-1,96,-119],[96,12,-1,98,-124],[97,12,-1,101,-128],[98,12,-1,103,-133],[98,12,-1,105,-137],[99,12,-1,108,-142],[100,13,-1,110,-146],[100,13,-1,112,-150],[101,13,-1,115,-155],[102,13,-1,117,-159],[102,13,0,120,-163],[103,13,0,122,-167],[104,13,0,124,-172],[105,13,0,126,-176],[105,13,0,129,-180],[106,13,0,131,-184],[106,14,0,133,-188],[107,14,0,135,-191],[107,14,0,137,-194],[108,14,0,138,-198],[108,14,0,140,-201],[109,14,0,142,-204],[109,14,0,144,-207],[109,14,1,146,-210],[110,14,1,147,-212],[110,14,1,149,-215],[110,14,1,151,-217],[111,14,1,152,-220],[111,13,0,153,-222],[111,13,0,152,-224],[111,13,0,149,-225],[111,12,0,144,-226],[111,11,-1,135,-227],[111,10,-1,123,-227],[110,9,-1,109,-226],[108,8,-2,93,-228],[107,7,-2,76,-220],[99,6,-3,59,-186],[85,5,-3,45,-117],[64,5,-4,33,-43],[35,4,-4,26,-9],[7,4,-4,23,5],[0,0,0,0,0]]},ew={step_ms:50,frames:[[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0]]},tw={step_ms:50,frames:[[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,-1,-2,-1],[0,-2,-1,-3,-1],[0,-3,-1,-5,-2],[1,-5,-2,-7,-3],[1,-6,-3,-9,-3],[1,-8,-3,-11,-4],[1,-10,-4,-13,-5],[1,-12,-5,-15,-6],[1,-14,-6,-18,-7],[2,-16,-7,-20,-8],[2,-19,-8,-23,-9],[2,-21,-9,-25,-10],[2,-24,-11,-28,-10],[2,-27,-12,-30,-11],[3,-30,-13,-33,-12],[3,-34,-15,-35,-13],[3,-37,-16,-37,-13],[3,-41,-18,-38,-14],[3,-45,-20,-40,-14],[3,-49,-21,-41,-14],[3,-53,-23,-41,-14],[3,-58,-25,-42,-14],[3,-63,-27,-42,-14],[4,-68,-29,-41,-14],[4,-73,-31,-40,-14],[4,-78,-32,-39,-13],[4,-84,-34,-37,-12],[4,-90,-36,-35,-12],[4,-96,-38,-32,-11],[4,-103,-40,-28,-9],[4,-109,-43,-23,-8],[4,-116,-45,-18,-6],[4,-123,-48,-12,-4],[4,-130,-51,-6,-2],[5,-137,-54,2,0],[5,-144,-58,10,2],[6,-151,-62,19,5],[6,-158,-66,29,8],[7,-163,-72,38,11],[8,-168,-77,47,14],[9,-172,-82,56,18],[10,-175,-87,65,21],[11,-178,-91,72,25],[11,-181,-96,80,28],[12,-183,-100,87,32],[13,-185,-103,93,35],[14,-186,-107,99,38],[15,-187,-110,104,42],[15,-188,-113,109,44],[16,-189,-115,113,47],[17,-189,-117,117,50],[17,-190,-119,120,52],[17,-190,-120,123,53],[18,-191,-121,125,55],[18,-191,-122,127,56],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-122,127,56],[18,-190,-122,126,56],[17,-190,-121,125,55],[17,-189,-120,124,54],[16,-188,-118,122,53],[16,-188,-117,120,52],[15,-186,-115,117,50],[15,-185,-113,114,49],[14,-184,-111,111,47],[13,-182,-109,108,45],[12,-180,-106,104,44],[11,-178,-103,100,42],[11,-176,-101,96,40],[10,-173,-98,92,38],[9,-171,-95,88,36],[8,-167,-92,83,34],[7,-164,-89,79,32],[6,-161,-85,74,30],[6,-157,-82,69,28],[5,-154,-79,65,26],[5,-149,-76,61,24],[4,-145,-73,56,22],[3,-141,-70,53,21],[3,-136,-68,49,19],[3,-132,-65,45,18],[2,-127,-62,42,17],[2,-123,-60,40,16],[2,-119,-57,37,15],[1,-114,-55,35,14],[1,-110,-53,34,14],[1,-106,-51,33,13],[1,-102,-49,32,13],[0,-98,-47,31,13],[0,-95,-44,31,13],[0,-91,-42,31,13],[0,-87,-41,32,13],[-1,-83,-39,33,14],[-1,-79,-37,34,14],[-1,-76,-36,35,15],[-1,-72,-34,36,16],[-2,-69,-32,38,16],[-2,-65,-31,40,17],[-2,-62,-29,42,18],[-3,-59,-28,44,20],[-3,-56,-26,47,21],[-3,-53,-25,49,22],[-4,-50,-24,52,24],[-4,-47,-22,55,25],[-4,-44,-21,57,26],[-5,-41,-20,60,28],[-5,-38,-18,63,30],[-5,-35,-17,66,31],[-6,-33,-16,69,33],[-6,-30,-14,72,34],[-6,-28,-13,74,36],[-7,-25,-12,77,37],[-7,-23,-11,80,39],[-7,-20,-10,82,40],[-7,-18,-9,85,42],[-8,-15,-7,87,43],[-8,-13,-6,89,44],[-8,-11,-5,91,46],[-8,-9,-4,93,47],[-9,-6,-3,94,48],[-9,-4,-2,96,49],[-9,-2,-1,97,49],[-9,0,0,98,50],[-9,2,1,99,50],[-9,4,2,99,50],[-9,7,3,99,50],[-9,9,4,99,50],[-9,11,5,98,50],[-9,13,6,98,50],[-9,15,7,97,49],[-9,17,9,96,48],[-9,19,10,94,48],[-8,21,11,93,47],[-8,24,12,91,46],[-8,26,13,89,45],[-8,28,14,87,43],[-7,30,15,85,42],[-7,33,16,82,41],[-7,35,17,80,39],[-6,37,18,77,38],[-6,40,19,75,37],[-6,42,20,72,35],[-6,44,22,69,34],[-5,47,23,67,32],[-5,49,24,64,31],[-5,52,25,61,29],[-4,55,26,58,28],[-4,57,27,56,26],[-4,60,29,53,25],[-3,63,30,51,24],[-3,65,31,48,22],[-3,68,33,46,21],[-2,71,34,43,20],[-2,74,35,41,19],[-2,77,37,39,18],[-2,80,38,37,17],[-1,84,39,36,16],[-1,87,41,34,16],[-1,90,42,33,15],[-1,94,44,32,14],[0,97,45,31,14],[0,100,47,30,14],[0,103,49,30,14],[0,107,51,30,13],[1,111,53,30,13],[1,114,54,31,14],[1,118,56,31,14],[1,107,50,27,12],[1,94,44,23,10],[1,82,39,19,9],[0,71,33,15,7],[0,59,27,12,6],[0,48,21,9,4],[0,36,16,7,3],[0,24,11,4,2],[0,12,5,2,1],[0,0,0,0,0]]},nw={step_ms:50,frames:[[0,0,0,0,0],[-2,0,-14,1,2],[-4,0,-28,2,4],[-6,0,-42,2,5],[-7,0,-56,3,6],[-8,0,-69,3,6],[-9,0,-82,2,6],[-9,0,-94,2,6],[-9,0,-105,2,5],[-10,0,-116,2,4],[-10,0,-125,1,3],[-10,0,-134,1,3],[-10,0,-141,1,2],[-11,0,-142,1,2],[-11,0,-142,1,2],[-11,0,-141,1,2],[-11,0,-138,1,3],[-12,0,-134,1,5],[-12,0,-129,2,6],[-13,0,-122,2,9],[-13,0,-115,3,11],[-13,0,-106,4,14],[-14,0,-95,4,16],[-14,0,-83,5,20],[-14,0,-71,6,24],[-15,0,-57,6,27],[-15,0,-42,7,28],[-15,0,-27,7,29],[-14,0,-12,8,29],[-14,0,5,8,27],[-13,0,21,9,25],[-12,0,37,9,22],[-12,0,57,8,19],[-10,0,69,7,15],[-9,0,80,5,10],[-8,0,90,3,6],[-6,0,99,1,1],[-5,0,107,-2,-3],[-4,0,114,-4,-8],[-2,0,119,-7,-13],[0,0,124,-10,-17],[3,0,127,-13,-22],[5,0,127,-16,-26],[7,0,127,-19,-30],[8,0,126,-21,-34],[10,0,125,-23,-36],[11,0,122,-24,-38],[11,0,119,-24,-38],[10,0,114,-23,-38],[10,0,107,-22,-36],[9,0,98,-19,-35],[7,0,87,-16,-31],[5,0,75,-12,-27],[3,0,61,-8,-23],[0,0,46,-5,-19],[-1,0,30,-2,-15],[-3,0,14,0,-12],[-4,0,-4,2,-10],[-5,0,-21,3,-8],[-5,0,-37,2,-8],[-5,0,-51,2,-9],[-4,0,-64,1,-9],[-4,0,-74,0,-11],[-3,0,-82,-1,-12],[-2,0,-89,-3,-15],[-1,0,-93,-4,-17],[0,0,-96,-6,-19],[1,0,-98,-7,-21],[2,0,-98,-8,-23],[3,0,-97,-9,-24],[3,0,-95,-9,-24],[3,0,-91,-9,-24],[2,0,-87,-7,-22],[1,0,-82,-6,-20],[-1,0,-76,-3,-17],[-2,0,-71,-1,-13],[-4,0,-66,1,-9],[-7,0,-61,4,-4],[-9,0,-56,6,0],[-11,0,-50,8,5],[-13,0,-43,9,10],[-15,0,-35,10,14],[-17,0,-24,11,18],[-18,0,-12,11,21],[-19,0,3,10,23],[-19,0,18,10,23],[-19,0,33,9,23],[-18,0,47,8,23],[-18,0,61,7,23],[-17,0,73,6,22],[-17,0,83,5,20],[-16,0,92,4,18],[-15,0,99,4,17],[-14,0,106,3,14],[-13,0,111,2,12],[-12,0,116,1,10],[-11,0,121,0,8],[-10,0,125,-1,6],[-9,0,128,-2,3],[-8,0,131,-3,1],[-7,0,134,-4,-1],[-6,0,136,-5,-3],[-5,0,139,-6,-5],[-4,0,141,-7,-7],[-3,0,142,-8,-9],[-2,0,142,-9,-11],[-2,0,142,-10,-12],[-1,0,141,-10,-13],[-1,0,140,-10,-14],[-1,0,137,-10,-14],[-1,0,133,-9,-13],[-2,0,128,-8,-12],[-3,0,122,-6,-10],[-4,0,115,-4,-7],[-6,0,108,-2,-4],[-8,0,101,0,0],[-10,0,94,2,4],[-12,0,86,4,8],[-14,0,76,6,13],[-16,0,66,7,17],[-18,0,53,8,22],[-19,0,40,8,25],[-21,0,25,8,28],[-22,0,9,8,31],[-22,0,-6,8,32],[-22,0,-21,8,33],[-22,0,-34,8,33],[-22,0,-46,8,32],[-22,0,-56,8,30],[-21,0,-64,8,28],[-20,0,-71,8,26],[-19,0,-77,8,23],[-18,0,-81,8,20],[-16,0,-83,8,18],[-15,0,-83,8,15],[-14,0,-83,8,13],[-13,0,-83,8,10],[-12,0,-83,7,8],[-12,0,-82,7,6],[-11,0,-82,6,4],[-10,0,-80,6,3],[-10,0,-77,6,2],[-10,0,-72,6,2],[-10,0,-66,7,3],[-11,0,-58,8,5],[-12,0,-51,9,8],[-12,0,-43,10,11],[-13,0,-34,10,15],[-13,0,-25,11,18],[-14,0,-15,11,20],[-14,0,-2,10,22],[-14,0,9,9,22],[-14,0,20,8,22],[-13,0,29,7,21],[-13,0,39,7,20],[-13,0,48,6,19],[-12,0,57,5,18],[-12,0,65,4,16],[-11,0,73,3,14],[-10,0,80,2,11],[-9,0,86,1,8],[-9,0,92,0,4],[-8,0,96,-1,0],[-7,0,100,-2,-3],[-6,0,103,-3,-6],[-6,0,106,-4,-9],[-5,0,108,-5,-11],[-4,0,109,-5,-13],[-4,0,109,-6,-14],[-3,0,115,-6,-15],[-2,0,121,-7,-17],[-3,0,111,-7,-16],[-3,0,101,-6,-15],[-3,0,90,-5,-14],[-3,0,79,-4,-12],[-3,0,67,-3,-10],[-3,0,54,-2,-8],[-3,0,41,-1,-5],[-2,0,28,-1,-3],[-1,0,14,0,-1],[0,0,0,0,0]]},iw={step_ms:50,frames:[[0,0,0,0,0],[-5,0,0,7,-1],[-8,0,0,12,0],[-12,0,0,14,2],[-20,0,0,10,11],[-30,0,0,-1,23],[-40,0,0,-8,45],[-49,0,0,-13,58],[-56,0,0,-17,73],[-62,0,0,-24,87],[-67,0,0,-35,99],[-73,0,0,-51,122],[-77,0,0,-62,131],[-76,0,0,-75,142],[-76,0,0,-79,142],[-75,0,0,-79,139],[-72,0,-1,-76,135],[-67,0,-1,-67,125],[-58,0,-1,-51,105],[-47,0,-1,-29,91],[-35,0,0,-6,64],[-29,0,0,6,57],[-23,0,0,15,49],[-13,0,0,30,27],[-2,0,1,46,17],[5,0,1,54,10],[8,0,2,53,11],[10,0,2,53,14],[10,0,2,50,19],[10,0,3,46,24],[6,0,3,35,45],[-1,0,4,22,58],[-11,0,4,6,82],[-20,0,5,-9,97],[-26,0,6,-18,108],[-31,0,6,-25,119],[-40,0,7,-37,130],[-50,0,8,-51,144],[-60,0,9,-63,152],[-67,0,9,-68,158],[-71,0,10,-68,158],[-73,0,10,-66,157],[-74,0,10,-62,155],[-74,0,11,-51,150],[-72,0,10,-37,138],[-66,0,9,-19,128],[-60,0,9,-2,113],[-55,0,8,11,103],[-49,0,7,22,93],[-42,0,7,33,83],[-33,0,6,47,69],[-22,0,5,59,49],[-12,0,4,67,38],[-8,0,4,69,26],[-5,0,3,70,19],[0,0,3,70,9],[3,0,3,71,4],[1,0,2,70,4],[-2,0,2,70,5],[-6,0,2,69,8],[-11,0,2,68,13],[-18,0,2,65,23],[-29,0,3,57,32],[-41,0,4,44,51],[-54,0,4,26,65],[-65,0,5,7,82],[-73,0,5,-7,93],[-78,0,5,-20,103],[-83,0,5,-33,112],[-89,0,5,-51,123],[-93,0,5,-67,135],[-94,0,5,-79,140],[-94,0,4,-84,144],[-93,0,4,-85,145],[-89,0,3,-84,144],[-82,0,1,-81,142],[-70,0,0,-71,137],[-57,0,-1,-58,125],[-46,0,-2,-47,117],[-40,0,-3,-41,109],[-32,0,-3,-33,97],[-18,0,-4,-18,85],[-7,0,-5,-4,64],[2,0,-5,10,50],[8,0,-5,23,30],[8,0,-5,34,21],[7,0,-5,41,14],[6,0,-5,48,7],[3,0,-5,55,4],[-3,0,-4,63,3],[-12,0,-4,67,5],[-21,0,-3,67,13],[-29,0,-3,65,21],[-38,0,-2,62,29],[-47,0,-2,51,39],[-55,0,-2,36,58],[-61,0,-2,21,73],[-66,0,-2,7,86],[-69,0,-2,-7,98],[-71,0,-2,-21,111],[-71,0,-2,-37,125],[-67,0,-3,-54,140],[-58,0,-4,-68,147],[-50,0,-5,-75,149],[-43,0,-5,-77,149],[-35,0,-5,-76,144],[-27,0,-6,-72,138],[-20,0,-6,-67,132],[-13,0,-6,-60,125],[-6,0,-7,-51,118],[-2,0,-7,-40,111],[2,0,-7,-29,99],[5,0,-6,-15,78],[6,0,-6,0,58],[7,0,-6,16,46],[4,0,-6,34,32],[-2,0,-6,49,18],[-7,0,-6,61,13],[-11,0,-6,67,10],[-19,0,-5,70,9],[-31,0,-5,69,14],[-43,0,-4,68,28],[-52,0,-3,59,44],[-58,0,-3,43,56],[-63,0,-2,29,66],[-67,0,-2,17,79],[-69,0,-2,3,90],[-69,0,-2,-17,107],[-69,0,-1,-36,120],[-67,0,-1,-49,126],[-62,0,-1,-57,133],[-55,0,-2,-64,138],[-48,0,-2,-70,139],[-39,0,-2,-74,140],[-26,0,-3,-71,135],[-10,0,-3,-66,127],[3,0,-3,-60,120],[7,0,-4,-54,109],[9,0,-4,-42,102],[10,0,-4,-24,86],[10,0,-4,-4,64],[9,0,-4,16,45],[7,0,-4,34,33],[3,0,-4,50,26],[-3,0,-4,63,16],[-10,0,-4,71,6],[-20,0,-4,75,3],[-30,0,-4,78,3],[-40,0,-4,78,8],[-49,0,-4,72,18],[-55,0,-4,61,29],[-57,0,-4,60,26],[-57,0,-3,56,24],[-56,0,-3,49,24],[-54,0,-2,43,26],[-51,0,-2,36,26],[-46,0,-1,30,25],[-38,0,-1,23,22],[-29,0,0,16,17],[-16,0,0,8,10],[0,0,0,0,0]]},sw={step_ms:50,frames:[[0,0,0,0,0],[-3,0,1,1,-1],[-5,0,3,6,-5],[-2,0,7,20,-16],[1,0,10,33,-25],[12,0,14,54,-40],[35,0,22,88,-66],[46,0,26,110,-84],[50,0,27,118,-94],[65,0,32,119,-102],[98,0,44,112,-110],[127,0,55,94,-101],[141,0,60,81,-90],[147,0,66,65,-73],[154,0,75,36,-44],[145,0,82,17,-24],[140,0,85,12,-16],[136,0,86,11,-15],[123,0,87,8,-11],[94,0,91,2,-5],[77,0,93,0,-4],[64,0,94,-1,-4],[39,0,95,-3,-3],[24,0,94,-3,-4],[20,0,94,-2,-5],[19,0,94,-1,-5],[19,0,92,1,-7],[23,0,89,10,-12],[28,0,87,20,-19],[37,0,84,39,-33],[59,0,77,70,-59],[87,0,68,92,-85],[99,0,64,99,-96],[103,0,63,101,-100],[116,0,58,102,-110],[141,0,42,84,-124],[154,0,34,66,-123],[156,0,28,59,-116],[155,0,13,64,-89],[137,0,2,50,-52],[127,0,-2,41,-36],[122,0,-3,38,-31],[106,0,-4,37,-30],[70,0,-5,34,-25],[38,0,-5,17,-12],[24,0,-5,14,-9],[15,0,-3,12,-8],[3,0,0,10,-6],[2,0,2,10,-7],[2,0,3,10,-7],[2,0,7,12,-7],[10,0,14,25,-16],[27,0,21,48,-32],[40,0,25,62,-43],[52,0,27,74,-52],[67,0,31,90,-66],[83,0,35,101,-80],[97,0,38,103,-89],[116,0,42,104,-96],[145,0,50,86,-103],[162,0,59,70,-99],[165,0,65,64,-96],[165,0,70,63,-93],[160,0,76,59,-86],[151,0,82,55,-77],[142,0,87,54,-70],[124,0,93,53,-58],[91,0,100,40,-39],[59,0,105,23,-26],[42,0,106,14,-19],[33,0,107,9,-15],[26,0,107,2,-11],[17,0,108,-3,-7],[9,0,107,-4,-7],[9,0,106,-4,-7],[11,0,105,-3,-7],[23,0,101,2,-9],[37,0,97,8,-13],[46,0,94,15,-16],[56,0,92,23,-20],[78,0,87,36,-30],[114,0,78,52,-44],[133,0,73,59,-52],[150,0,67,60,-61],[177,0,56,59,-79],[189,0,49,59,-87],[190,0,44,60,-88],[190,0,37,60,-90],[187,0,27,63,-91],[168,0,15,72,-89],[154,0,10,83,-87],[136,0,8,91,-84],[98,0,2,96,-75],[74,0,-1,92,-68],[61,0,-2,86,-63],[49,0,-3,79,-57],[31,0,-6,62,-44],[8,0,-9,34,-24],[-1,0,-10,13,-10],[-5,0,-10,0,-2],[-8,0,-11,-10,5],[-3,0,-11,-15,8],[1,0,-10,-17,9],[3,0,-10,-18,9],[12,0,-9,-18,11],[36,0,-6,-19,14],[51,0,-5,-18,14],[66,0,-2,-12,12],[99,0,4,6,0],[128,0,9,24,-17],[141,0,10,29,-23],[144,0,11,33,-27],[150,0,15,48,-44],[160,0,22,68,-78],[160,0,25,69,-100],[158,0,32,69,-116],[144,0,47,69,-140],[121,0,64,87,-146],[111,0,71,96,-146],[107,0,75,99,-145],[94,0,85,100,-142],[66,0,105,101,-120],[52,0,114,99,-109],[42,0,119,90,-104],[22,0,131,69,-84],[8,0,138,42,-59],[3,0,140,32,-50],[2,0,141,31,-49],[1,0,142,19,-39],[3,0,143,-20,-11],[15,0,142,-27,-6],[4,0,133,-32,8],[1,0,123,-36,20],[15,0,109,-32,27],[12,0,98,-30,35],[-1,0,89,-30,42],[-3,0,76,-21,42],[14,0,56,-1,24],[23,0,33,6,5],[16,0,18,3,1],[0,0,0,0,0]]},aw={step_ms:53,frames:[[0,0,0,0,0],[-1,0,-1,-1,5],[-2,0,-3,-4,16],[-3,0,-5,-6,27],[-4,0,-7,-9,39],[-6,0,-9,-12,53],[-8,0,-13,-15,69],[-11,0,-17,-18,87],[-13,0,-21,-21,105],[-15,0,-26,-23,122],[-17,0,-32,-25,137],[-19,0,-38,-27,152],[-20,0,-45,-27,163],[-20,0,-53,-27,171],[-21,0,-60,-26,178],[-21,0,-67,-25,180],[-21,0,-74,-24,178],[-20,0,-80,-22,175],[-20,0,-86,-20,171],[-19,0,-90,-19,163],[-19,0,-94,-17,155],[-17,0,-97,-15,147],[-16,0,-100,-14,137],[-15,0,-101,-12,131],[-15,0,-101,-12,124],[-14,0,-101,-12,120],[-14,0,-100,-12,118],[-14,0,-99,-12,120],[-15,0,-97,-13,126],[-16,0,-94,-15,137],[-18,0,-90,-17,151],[-20,0,-86,-20,167],[-22,0,-81,-22,186],[-24,0,-75,-24,204],[-26,0,-68,-26,222],[-28,0,-59,-27,237],[-29,0,-48,-28,249],[-29,0,-36,-28,257],[-29,0,-24,-29,257],[-29,0,-11,-29,258],[-29,0,1,-29,252],[-28,0,13,-29,242],[-26,0,23,-28,230],[-24,0,31,-27,214],[-22,0,39,-25,197],[-20,0,46,-23,178],[-19,0,52,-20,159],[-16,0,58,-17,139],[-13,0,63,-14,118],[-11,0,67,-11,98],[-8,0,71,-6,79],[-6,0,73,-2,58],[-4,0,75,2,38],[-2,0,75,6,20],[1,0,75,10,3],[3,0,75,12,-12],[4,0,74,15,-23],[4,0,72,17,-31],[4,0,70,16,-30],[4,0,67,15,-29],[4,0,63,13,-24],[3,0,57,11,-15],[1,0,50,6,-1],[-1,0,43,1,16],[-4,0,34,-5,35],[-6,0,25,-10,53],[-8,0,15,-13,69],[-10,0,4,-16,83],[-12,0,-6,-19,92],[-12,0,-17,-20,98],[-12,0,-27,-19,98],[-12,0,-36,-19,97],[-12,0,-44,-18,94],[-11,0,-50,-16,88],[-10,0,-55,-14,80],[-8,0,-59,-12,71],[-8,0,-62,-11,61],[-6,0,-64,-9,52],[-5,0,-65,-7,42],[-4,0,-65,-5,35],[-4,0,-65,-4,30],[-3,0,-63,-4,29],[-4,0,-61,-5,31],[-4,0,-58,-6,37],[-6,0,-55,-9,48],[-8,0,-52,-12,61],[-10,0,-49,-14,78],[-12,0,-45,-18,95],[-14,0,-42,-21,114],[-17,0,-39,-24,135],[-19,0,-36,-27,155],[-21,0,-31,-29,174],[-23,0,-26,-30,193],[-25,0,-19,-31,209],[-26,0,-11,-31,222],[-27,0,-3,-31,231],[-27,0,7,-30,233],[-27,0,16,-29,234],[-27,0,26,-28,234],[-26,0,34,-26,233],[-26,0,41,-25,227],[-25,0,48,-24,220],[-24,0,53,-22,214],[-23,0,58,-21,205],[-22,0,62,-20,196],[-21,0,65,-19,186],[-20,0,68,-17,177],[-19,0,72,-16,167],[-17,0,74,-14,158],[-17,0,76,-13,148],[-15,0,78,-12,140],[-15,0,80,-11,131],[-13,0,81,-10,122],[-12,0,82,-8,113],[-11,0,84,-6,103],[-10,0,85,-5,94],[-9,0,85,-4,86],[-8,0,85,-3,80],[-8,0,84,-2,76],[-8,0,83,-2,73],[-8,0,81,-2,73],[-8,0,79,-4,76],[-9,0,76,-5,82],[-10,0,72,-8,91],[-12,0,68,-11,103],[-13,0,63,-13,117],[-15,0,59,-16,132],[-17,0,54,-19,150],[-19,0,49,-22,169],[-22,0,44,-24,189],[-24,0,37,-26,208],[-26,0,29,-27,227],[-28,0,21,-28,243],[-29,0,11,-28,257],[-30,0,2,-28,267],[-31,0,-8,-27,273],[-31,0,-17,-27,276],[-31,0,-26,-27,275],[-31,0,-33,-27,271],[-30,0,-39,-27,264],[-29,0,-45,-28,256],[-28,0,-49,-28,245],[-27,0,-52,-28,233],[-26,0,-54,-28,220],[-24,0,-56,-28,209],[-24,0,-56,-28,199],[-22,0,-56,-27,188],[-21,0,-56,-27,178],[-20,0,-56,-26,169],[-19,0,-55,-25,160],[-19,0,-55,-25,152],[-17,0,-54,-24,146],[-17,0,-52,-24,141],[-17,0,-49,-24,143],[-18,0,-45,-25,147],[-19,0,-40,-27,156],[-20,0,-36,-28,169],[-22,0,-31,-30,182],[-24,0,-26,-31,197],[-25,0,-20,-31,211],[-26,0,-14,-31,220],[-27,0,-6,-31,228],[-27,0,2,-30,230],[-27,0,10,-30,230],[-26,0,18,-29,230],[-26,0,27,-28,230],[-26,0,34,-26,228],[-26,0,40,-25,224],[-24,0,46,-24,218],[-24,0,51,-23,209],[-22,0,55,-22,201],[-21,0,52,-21,187],[-16,0,48,-18,145],[-13,0,44,-13,109],[-10,0,40,-11,85],[-7,0,35,-7,61],[-5,0,29,-5,46],[-4,0,22,-3,32],[-2,0,15,-2,20],[-1,0,7,-1,8],[0,0,0,0,0]]},rw={step_ms:50,frames:[[0,0,0,0,0],[2,0,0,-4,1],[2,0,0,-8,2],[2,0,1,-12,5],[2,0,3,-16,8],[3,0,5,-21,12],[7,0,9,-26,17],[12,0,13,-31,21],[17,0,18,-35,26],[23,0,22,-40,31],[28,0,27,-44,36],[34,0,31,-48,40],[39,0,36,-52,44],[45,0,40,-55,48],[52,0,45,-58,50],[59,0,49,-60,52],[67,0,53,-61,53],[76,0,58,-61,51],[88,0,62,-60,48],[101,0,66,-57,42],[114,0,70,-51,35],[127,0,73,-45,27],[141,0,77,-38,19],[154,0,80,-30,10],[166,0,83,-22,2],[177,0,85,-15,-5],[184,0,86,-9,-10],[188,0,85,-4,-14],[190,0,84,0,-16],[191,0,82,1,-15],[190,0,80,-1,-12],[187,0,77,-5,-8],[183,0,75,-11,-3],[178,0,72,-20,3],[171,0,68,-29,9],[162,0,65,-38,16],[152,0,62,-47,21],[140,0,58,-55,27],[128,0,55,-62,31],[116,0,52,-67,33],[104,0,49,-68,34],[92,0,47,-68,34],[82,0,45,-69,34],[72,0,44,-69,33],[63,0,43,-69,32],[55,0,43,-69,31],[47,0,42,-69,30],[39,0,42,-69,29],[32,0,42,-69,27],[27,0,42,-69,26],[24,0,42,-69,24],[25,0,42,-69,22],[28,0,42,-69,20],[31,0,42,-69,18],[35,0,42,-69,16],[38,0,41,-69,14],[41,0,41,-67,12],[43,0,40,-65,10],[45,0,39,-62,8],[45,0,37,-58,5],[44,0,35,-53,3],[43,0,32,-49,1],[41,0,30,-44,-1],[40,0,28,-38,-2],[38,0,25,-33,-4],[36,0,23,-27,-6],[33,0,20,-22,-7],[31,0,18,-17,-9],[28,0,16,-12,-10],[24,0,13,-8,-11],[20,0,11,-4,-12],[12,0,9,-1,-12],[4,0,7,1,-13],[-6,0,5,3,-13],[-16,0,4,3,-12],[-26,0,2,3,-11],[-35,0,1,1,-8],[-44,0,0,-3,-4],[-53,0,-1,-7,0],[-60,0,-1,-12,4],[-66,0,-1,-17,9],[-70,0,0,-23,15],[-72,0,1,-29,20],[-71,0,4,-35,26],[-68,0,7,-41,31],[-62,0,11,-46,36],[-56,0,14,-51,41],[-47,0,19,-55,45],[-35,0,23,-58,48],[-21,0,27,-60,51],[-6,0,31,-61,53],[10,0,36,-60,53],[26,0,40,-57,53],[42,0,45,-53,52],[58,0,49,-47,51],[74,0,53,-41,49],[90,0,57,-34,47],[105,0,61,-26,45],[120,0,65,-19,42],[133,0,69,-13,40],[146,0,72,-7,37],[157,0,75,-3,34],[167,0,78,0,31],[174,0,81,1,29],[178,0,83,0,27],[181,0,84,-2,25],[180,0,85,-5,23],[178,0,85,-10,21],[172,0,84,-15,21],[163,0,82,-21,20],[151,0,79,-28,21],[139,0,75,-34,23],[126,0,72,-41,27],[113,0,69,-47,31],[100,0,65,-53,35],[87,0,61,-58,40],[74,0,58,-63,45],[61,0,54,-66,50],[49,0,50,-69,54],[40,0,48,-69,57],[33,0,46,-69,59],[28,0,45,-69,60],[27,0,43,-69,60],[27,0,43,-69,59],[30,0,42,-69,59],[33,0,42,-69,58],[37,0,42,-68,57],[41,0,42,-67,56],[45,0,42,-64,55],[49,0,42,-60,53],[53,0,42,-55,52],[57,0,42,-50,50],[60,0,42,-43,48],[62,0,42,-36,46],[62,0,41,-29,45],[62,0,40,-22,43],[59,0,39,-15,40],[54,0,37,-9,38],[48,0,35,-3,36],[41,0,33,1,34],[34,0,31,5,32],[27,0,29,7,30],[19,0,26,8,27],[12,0,24,8,25],[4,0,22,5,23],[-4,0,19,2,21],[-12,0,17,-2,19],[-19,0,15,-7,17],[-27,0,13,-13,16],[-34,0,10,-19,14],[-41,0,8,-25,12],[-48,0,6,-32,11],[-54,0,5,-38,10],[-60,0,3,-44,9],[-65,0,2,-50,8],[-69,0,0,-55,7],[-73,0,-1,-59,6],[-76,0,-1,-63,6],[-77,0,-1,-65,6],[-76,0,-1,-66,7],[-73,0,1,-65,9],[-67,0,3,-62,13],[-60,0,6,-59,18],[-51,0,9,-54,24],[-42,0,13,-49,31],[-31,0,17,-43,38],[-20,0,21,-37,45],[-8,0,25,-30,52],[5,0,29,-23,60],[17,0,34,-17,66],[30,0,38,-11,72],[28,0,35,-5,71],[26,0,31,-1,69],[24,0,28,3,66],[21,0,24,6,60],[19,0,21,7,54],[16,0,17,7,45],[13,0,13,6,35],[9,0,9,5,24],[5,0,5,3,12],[0,0,0,0,0]]},ow={nod:zM,headshake:GM,greeting:HM,laugh:VM,shy:WM,stretching:qM,idle:XM,acknowledge:jM,curious:KM,happy:$M,caring:YM,surprised:JM,confused:ZM,sleepy:QM,excited:ew,scanning:tw,dance_chill:nw,dance_groove:iw,dance_hype:sw,dance_waltz:aw,dance_jazz:rw},lw=i=>(i.frames.length-1)/i.fps,cw=Object.fromEntries(Object.entries(ow).map(([i,e])=>[i,{hz:1e3/e.step_ms,step_ms:e.step_ms,frames:e.frames.map(Zm)}]));[...Object.keys(cw)];const hw={chirp:{tones:[{at:0,lasts:.09,from:900,to:1350,wave:"triangle"},{at:.08,lasts:.07,from:1350,to:1150,wave:"triangle",loud:.6}]},"chirp-up":{tones:[{at:0,lasts:.1,from:640,to:960,wave:"triangle"},{at:.12,lasts:.15,from:880,to:1500,wave:"triangle"}]},"chirp-down":{tones:[{at:0,lasts:.12,from:1250,to:820,wave:"triangle"},{at:.14,lasts:.18,from:900,to:500,wave:"triangle"}]},hmm:{tones:[{at:0,lasts:.55,from:215,to:232,via:262,wave:"sine",loud:1.3,wobble:5}]},giggle:{tones:[0,1,2,3,4].map(i=>({at:i*.085,lasts:.06,from:[1180,940,1240,980,1080][i],to:[1320,1040,1380,1060,900][i],wave:"triangle",loud:.8}))},gasp:{hiss:[{at:0,lasts:.2,from:700,to:3200,loud:.9}],tones:[{at:.04,lasts:.14,from:980,to:1750,wave:"sine",loud:.7}]},sigh:{hiss:[{at:0,lasts:.7,from:1900,to:480,loud:.8,sharp:.7}],tones:[{at:.02,lasts:.6,from:520,to:320,wave:"sine",loud:.45}]},purr:{purr:{at:0,lasts:.85}},beeps:{tones:[{at:0,lasts:.085,from:1040,to:1040,wave:"sine"},{at:.17,lasts:.085,from:1040,to:1040,wave:"sine"}]},whee:{tones:[{at:0,lasts:.62,from:520,to:1120,via:1560,wave:"sine",wobble:9}]},yawn:{tones:[{at:0,lasts:.95,from:300,to:235,via:540,wave:"sine",loud:1.1}],hiss:[{at:.3,lasts:.6,from:900,to:400,loud:.35,sharp:.6}]},"uh-oh":{tones:[{at:0,lasts:.15,from:660,to:650,wave:"triangle"},{at:.21,lasts:.24,from:470,to:430,wave:"triangle"}]}},dw=.16;class uw{audio=null;out=null;noise=null;on=!0;constructor(){typeof window>"u"||(window.addEventListener("pointerdown",this.unlock,!0),window.addEventListener("keydown",this.unlock,!0))}unlock=()=>{if(this.on)try{if(!this.audio){const e=window.AudioContext||window.webkitAudioContext;if(!e)return;this.audio=new e,this.out=this.audio.createGain(),this.out.gain.value=dw,this.out.connect(this.audio.destination)}this.audio.state==="suspended"&&this.audio.resume()}catch{}};setOn(e){this.on=e}play(e){const t=this.audio,n=this.out,s=hw[e];if(!this.on||!t||!n||!s||t.state==="closed")return;const a=t.currentTime+.01;for(const r of s.tones||[]){const o=t.createOscillator(),l=t.createGain(),c=a+r.at,h=c+r.lasts,d=r.loud??1;if(o.type=r.wave||"sine",o.frequency.setValueAtTime(r.from,c),r.via?(o.frequency.exponentialRampToValueAtTime(r.via,c+r.lasts*.45),o.frequency.exponentialRampToValueAtTime(r.to,h)):o.frequency.exponentialRampToValueAtTime(Math.max(1,r.to),h),r.wobble){const u=t.createOscillator(),f=t.createGain();u.frequency.value=r.wobble,f.gain.value=r.from*.025,u.connect(f).connect(o.frequency),u.start(c),u.stop(h+.05)}l.gain.setValueAtTime(1e-4,c),l.gain.exponentialRampToValueAtTime(d,c+Math.min(.012,r.lasts*.25)),l.gain.setValueAtTime(d,c+r.lasts*.55),l.gain.exponentialRampToValueAtTime(1e-4,h+.04),o.connect(l).connect(n),o.start(c),o.stop(h+.06)}for(const r of s.hiss||[]){const o=t.createBufferSource(),l=t.createBiquadFilter(),c=t.createGain(),h=a+r.at,d=h+r.lasts,u=(r.loud??1)*.7;o.buffer=this.breath(t),l.type="bandpass",l.Q.value=1.4*(r.sharp??1),l.frequency.setValueAtTime(r.from,h),l.frequency.exponentialRampToValueAtTime(r.to,d),c.gain.setValueAtTime(1e-4,h),c.gain.exponentialRampToValueAtTime(u,h+r.lasts*.25),c.gain.exponentialRampToValueAtTime(1e-4,d),o.connect(l).connect(c).connect(n),o.start(h),o.stop(d+.02)}if(s.purr){const r=t.createOscillator(),o=t.createBiquadFilter(),l=t.createGain(),c=t.createOscillator(),h=t.createGain(),d=a+s.purr.at,u=d+s.purr.lasts;r.type="sawtooth",r.frequency.setValueAtTime(74,d),r.frequency.linearRampToValueAtTime(66,u),o.type="lowpass",o.frequency.value=420,c.frequency.value=23,h.gain.value=.45,l.gain.setValueAtTime(1e-4,d),l.gain.exponentialRampToValueAtTime(.5,d+.12),l.gain.setValueAtTime(.5,u-.2),l.gain.exponentialRampToValueAtTime(1e-4,u),c.connect(h).connect(l.gain),r.connect(o).connect(l).connect(n),r.start(d),c.start(d),r.stop(u+.02),c.stop(u+.02)}}breath(e){if(!this.noise){this.noise=e.createBuffer(1,e.sampleRate,e.sampleRate);const t=this.noise.getChannelData(0);let n=22222;for(let s=0;s<t.length;s+=1)n=n*16807%2147483647,t[s]=n/2147483647*2-1}return this.noise}dispose(){typeof window<"u"&&(window.removeEventListener("pointerdown",this.unlock,!0),window.removeEventListener("keydown",this.unlock,!0)),this.audio?.close().catch(()=>{}),this.audio=null,this.out=null}}const fw={two:{eye:[-.35,.75,1.9],target:[.05,.25,.2]},visit:{eye:[.2,.6,1.5],target:[-.35,.45,-.6]},wide:{eye:[.4,1.15,3.4],target:[-.1,.35,-.4]}},pw=20,Ro={pitch:{bone:"wrist_pitch",axis:[-1,0,0],from:pw},roll:{bone:"wrist_roll",axis:[0,0,1],from:0},yaw:{bone:"base_yaw",axis:[0,-1,0],from:0},shoulder:{bone:"base_pitch",axis:[1,0,0],from:0},elbow:{bone:"elbow_pitch",axis:[-1,0,0],from:0}},Kf=Math.PI/180,Ii={wide:1.56,deep:.76,thick:.034,high:.73},Ni=new N(-.42,0,-.1),Co=.36,mw=-.76/2-.012,$f=32,Za={round:.44,down:1.3},gw=.3,bw=.25,_w=.045,vw=250,Yf=1.5,Jf=i=>i*i*(3-2*i),Qa=(i,e,t,n)=>i+(e-i)*(1-Math.exp(-t/n));class xw{canvas;events;renderer;scene=new pb;camera=new Sn($f,1,.05,30);controls;sounds=new uw;watch=null;raf=0;last=0;clock=0;gone=!1;broken=!1;still=!1;wide=1;high=1;bones={};rest={};goal=[...Oi];pose=[...Oi];playing=null;breath=1;turn=new Zn;axis=new N;ring=new Float32Array(tn*3);resting=new Float32Array(tn*3);moving=new Float32Array(tn*3);scratch=new Float32Array(tn*3);leds=Array.from({length:tn},()=>new N);face=null;spot=null;bounce=null;halo=null;lit=[];spill=[];mean=new Ie;seen=new N;out=new N;room={left:0,right:0,top:0,bottom:0};look=new N(Ni.x+.2,.165,0);fit=1.3;shift=new Ee;framed=!1;constructor(e,t={}){this.canvas=e,this.events=t,this.renderer=new u2({canvas:e,antialias:!0,alpha:!1,powerPreference:"high-performance",...t.view?.hdr?{outputBufferType:jt}:{}}),this.renderer.setPixelRatio(Math.min(window.devicePixelRatio||1,2)),this.renderer.shadowMap.enabled=!0,this.renderer.shadowMap.type=ur,this.renderer.toneMapping=Sl,this.renderer.toneMappingExposure=1.12,this.scene.background=new Ie("#080b16"),this.scene.fog=new _d("#080b16",.2),this.controls=new yM(this.camera,e),this.controls.enablePan=!1,this.controls.enableDamping=!0,this.controls.dampingFactor=.09,this.controls.rotateSpeed=.6,this.controls.zoomSpeed=.7,this.controls.minPolarAngle=.72,this.controls.maxPolarAngle=1.46,this.controls.minAzimuthAngle=Za.round-1.05,this.controls.maxAzimuthAngle=Za.round+.8,this.still=typeof window.matchMedia=="function"&&window.matchMedia("(prefers-reduced-motion: reduce)").matches,this.controls.addEventListener("start",()=>{this.transition=void 0}),t.view&&(this.camera.far=40),t.view?t.view.furnish(this.scene,this.renderer,this.camera,Zf(),{base:Ni.clone(),forward:Math.PI/2-Co,width:.18,foot:.0035}):this.furnish(),this.contact(),this.size(),this.reframe(),typeof ResizeObserver<"u"&&(this.watch=new ResizeObserver(()=>this.size()),this.watch.observe(e)),window.addEventListener("resize",this.size),document.addEventListener("visibilitychange",this.shown),dl(Bh,0,this.ring),this.draw()}async load(e="/lamp.glb",t=new Xm){if(!this.face)try{let n;for(let s=1;!n;s+=1)try{n=await t.loadAsync(e)}catch(a){if(s===5||this.gone)throw a;await new Promise(r=>setTimeout(r,1e3))}if(this.gone||this.face||(this.stand(n.scene),this.events.onModel?.(n.scene,this.camera),await this.renderer.compileAsync(this.scene,this.camera).catch(()=>{}),this.gone))return;this.reframe(!0),this.draw(),this.shown()}catch(n){this.broken=!0,this.end("stopped"),this.playing=null;const s=n instanceof Error?n.message:String(n);throw this.events.onError?.(`The lamp could not be loaded: ${s}`),n}}play(e,t){return this.held=!1,this.end("stopped"),this.gone||this.broken?Promise.resolve("stopped"):new Promise(n=>{const s=e.frames[0]||Oi;this.playing={motion:e,id:t,phase:"in",t:0,from:[...this.goal],took:this.reach(this.goal,s,.22,110),cue:0,lit:0,settled:!1,settle:n},this.events.onPlaying?.(t)})}stop(){this.held=!1;const e=this.playing;!e||e.settled||(this.end("stopped"),this.playing={...e,phase:"out",t:0,from:[...this.goal],took:this.reach(this.goal,Oi,.35,80),settled:!0},this.events.onPlaying?.(null))}held=!1;simulated=!1;shotName="hero";transition;hold(e,t){if(t.length!==this.ring.length)throw new RangeError("Expected RGB for every LED");this.playing&&(this.end("stopped"),this.playing=null,this.events.onPlaying?.(null)),this.held=!0,this.goal=[...e],this.ring.set(t)}drawn(){return[...this.pose]}setPlace(e){this.events.view?.select(e)}shot(e){this.shotName=e;const t=this.events.view?.framing.front;this.controls.maxAzimuthAngle=t?Math.PI/2-Co+.85:Za.round+.8,this.transition={time:performance.now(),eye:this.camera.position.clone(),target:this.controls.target.clone()}}setRoom(e){this.room={left:Math.max(0,e.left||0),right:Math.max(0,e.right||0),top:Math.max(0,e.top||0),bottom:Math.max(0,e.bottom||0)},!this.raf&&!this.gone&&(this.reframe(!0),this.draw())}setSound(e){this.sounds.setOn(e)}dispose(){this.gone=!0,this.end("stopped"),cancelAnimationFrame(this.raf),this.watch?.disconnect(),window.removeEventListener("resize",this.size),document.removeEventListener("visibilitychange",this.shown),this.controls.dispose(),this.sounds.dispose(),this.scene.traverse(e=>{const t=e;t.geometry?.dispose?.();for(const n of[].concat(t.material||[])){for(const s of Object.values(n))s&&s.isTexture&&s.dispose();n.dispose()}}),this.spot?.shadow.map?.dispose(),this.events.view?.dispose(),this.renderer.dispose()}end(e){const t=this.playing;!t||t.settled||(t.settled=!0,t.settle(e))}reach(e,t,n,s){const a=Math.max(...e.map((r,o)=>Math.abs(t[o]-r)));return a<.3?0:Math.max(n,a/s)}step(e){this.clock+=e;const t=Oi.map(c=>c);if(!this.still){const c=Math.sin(this.clock/4.6*Math.PI*2),h=Math.sin(this.clock/4.6*Math.PI*2-.9);t[3]+=-.5*c*this.breath,t[4]+=.9*c*this.breath,t[0]+=.7*h*this.breath}dl(Bh,this.clock,this.resting);const n=this.playing;if(!n){this.breath=Math.min(1,this.breath+e/1.2),this.goal=t,this.ring.set(this.resting);return}this.breath=0;const{motion:s}=n,a=lw(s),r=s.frames[0]||Oi,o=s.frames[s.frames.length-1]||Oi;n.t+=e;let l=0;if(n.phase==="in"){const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,d)=>h+(r[d]-h)*Jf(c)),n.lit=Math.min(1,n.lit+e/.25),c>=1&&(n.phase="run",n.t=0)}else if(n.phase==="run"){const c=Math.min(s.frames.length-1,n.t*s.fps),h=Math.min(s.frames.length-2,Math.floor(c)),d=s.frames[Math.max(0,h)],u=s.frames[Math.min(s.frames.length-1,h+1)];for(this.goal=d.map((f,g)=>f+(u[g]-f)*(c-h)),n.lit=Math.min(1,n.lit+e/.25),l=n.t;n.cue<s.sounds.length&&s.sounds[n.cue].t<=n.t;)this.sounds.play(s.sounds[n.cue].sound),n.cue+=1;n.t>=a&&(n.phase="out",n.t=0,n.from=[...o],n.took=this.reach(o,Oi,.35,80))}else{const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,d)=>h+(t[d]-h)*Jf(c)),n.lit=Math.max(0,n.lit-e/.5),l=a+n.t,c>=1&&n.lit<=0&&(this.playing=null,n.settled||(n.settled=!0,n.settle("done"),this.events.onPlaying?.(null)))}BM(s.light,l,this.moving,this.scratch);for(let c=0;c<this.ring.length;c+=1)this.ring[c]=this.resting[c]+(this.moving[c]-this.resting[c])*n.lit}move(e){const t=this.simulated&&!this.still&&this.held&&this.goal.every(a=>Math.abs(a)<.01)?Math.sin(performance.now()*.00125):0,n=vw*e,s=1-Math.exp(-e/_w);Ps.forEach((a,r)=>{const o=a==="elbow"?.7:a==="shoulder"?-.42:a==="pitch"?.5:0,l=(this.goal[r]+t*o-this.pose[r])*s;this.pose[r]+=Math.max(-n,Math.min(n,l));const c=this.bones[a],h=this.rest[a];!c||!h||(this.axis.fromArray(Ro[a].axis),c.quaternion.copy(h).multiply(this.turn.setFromAxisAngle(this.axis,(this.pose[r]+Ro[a].from)*Kf)))})}shine(){let e=0,t=0,n=0,s=0;for(let r=0;r<tn;r+=1){const o=this.ring[r*3]**2.2,l=this.ring[r*3+1]**2.2,c=this.ring[r*3+2]**2.2;this.leds[r].set(o,l,c),e+=o,t+=l,n+=c,s+=Math.max(o,l,c)}s/=tn;const a=Math.max(e,t,n,1e-6);if(this.mean.setRGB(e/a,t/a,n/a),this.spot&&(this.spot.color.copy(this.mean),this.spot.intensity=Yf*s),this.bounce&&(this.bounce.color.copy(this.mean),this.bounce.intensity=Yf*.11*s),this.lit.forEach((r,o)=>{r.emissive.copy(this.mean),r.emissiveIntensity=this.spill[o]*s}),this.halo&&this.face){this.face.getWorldPosition(this.seen),this.out.set(0,1,0).transformDirection(this.face.matrixWorld);const r=Math.max(0,this.out.dot(this.seen.sub(this.camera.position).normalize().negate()));this.halo.material.color.copy(this.mean),this.halo.material.opacity=Math.min(1,.5*s*r**1.5)}}size=()=>{const e=Math.max(1,this.canvas.clientWidth),t=Math.max(1,this.canvas.clientHeight),n=Math.min(window.devicePixelRatio||1,this.events.view?.pixelRatio??2);e===this.wide&&t===this.high&&this.renderer.getPixelRatio()===n||(this.wide=e,this.high=t,this.renderer.setPixelRatio(n),this.renderer.setSize(e,t,!1),this.camera.aspect=e/t,this.camera.updateProjectionMatrix(),this.raf||(this.reframe(!0),this.draw()))};reframe(e=!1,t=0){const n={wide:Math.max(160,this.wide-this.room.left-this.room.right),high:Math.max(160,this.high-this.room.top-this.room.bottom)},s=Math.tan($f*Kf/2),a=Math.atan(s*n.high/this.high),r=Math.atan(s*n.wide/this.high),o=this.events.view?.framing,l=Math.max((o?.height??gw)/Math.sin(a),(o?.width??bw)/Math.sin(r)),c=Math.min(1,Math.max(0,(n.wide/n.high-.7)/.9)),h=o?.front,d=h?Math.PI/2-Co:Za.round,u=h?Math.PI/2-.17:Za.down-.3*(1-c),f=h?Ni.x:Ni.x+.03+(o?.offset??.2)*c,g=(this.room.right-this.room.left)/2,b=(this.room.bottom-this.room.top)/2+(this.shotName==="visit"?n.high*.065:0),m=e||!this.framed||!!this.events.view&&this.still,p=this.fit;this.fit=m?l:Qa(this.fit,l,t,.16),this.shift.set(m?g:Qa(this.shift.x,g,t,.16),m?b:Qa(this.shift.y,b,t,.16)),o&&(this.look.y=o.centerY),this.look.z=h?Ni.z:0,this.look.x=m?f:Qa(this.look.x,f,t,.16);const x=this.shotName==="hero"?null:fw[this.shotName],y=x?Math.min(1,n.wide/(1.45*this.high),n.high/this.high):1,v=m||this.still?y:Qa(this.camera.zoom,y,t,.16);Math.abs(v-this.camera.zoom)>1e-5&&(this.camera.zoom=v,this.camera.updateProjectionMatrix());const S=this.transition;if(x||S){if(this.controls.minDistance=.2,this.controls.maxDistance=Math.max(6,this.fit*1.9),S){const T=x?new N(...x.target):this.look,_=x?new N(...x.eye):new N().setFromSphericalCoords(this.fit,u,d).add(T),M=this.still?1:Math.min(1,(performance.now()-S.time)/900),D=M*M*(3-2*M);this.camera.position.lerpVectors(S.eye,_,D),this.controls.target.lerpVectors(S.target,T,D),M===1&&(this.transition=void 0)}}else this.controls.target.copy(this.look),this.controls.minDistance=this.fit*.5,this.controls.maxDistance=this.fit*1.9,this.framed?Math.abs(this.fit-p)>1e-6&&this.camera.position.sub(this.controls.target).multiplyScalar(this.fit/p).add(this.controls.target):(this.camera.position.setFromSphericalCoords(this.fit,u,d).add(this.look),this.framed=!0);Math.abs(this.shift.x)>.25||Math.abs(this.shift.y)>.25?this.camera.setViewOffset(this.wide,this.high,this.shift.x,this.shift.y,this.wide,this.high):this.camera.view?.enabled&&this.camera.clearViewOffset()}shown=()=>{cancelAnimationFrame(this.raf),this.raf=0,!(document.hidden||this.gone)&&(this.last=performance.now(),this.raf=requestAnimationFrame(this.tick))};tick=e=>{if(this.gone||(this.raf=requestAnimationFrame(this.tick),this.events.view&&(this.renderer.getPixelRatio()!==Math.min(window.devicePixelRatio||1,this.events.view.pixelRatio)&&this.size(),(!this.held||this.pose.every((s,a)=>Math.abs(s-this.goal[a])<.01))&&!this.playing&&!this.transition&&e-this.last<32)))return;const t=Math.min(.25,Math.max(0,(e-this.last)/1e3));this.last=e,this.held||this.step(t),this.move(t),this.reframe(!1,t),this.draw()};draw(){this.controls.update(),this.shine(),this.events.view?this.events.view.render(this.renderer,this.scene,this.camera):this.renderer.render(this.scene,this.camera)}furnish(){const e=new un({map:Zf(),color:"#8a6a52",roughness:.62,metalness:0}),t=new it(new ri(Ii.wide,Ii.thick,Ii.deep),e);t.position.set(0,-.034/2,0),t.receiveShadow=!0,this.scene.add(t);const n=new un({color:"#1b2036",roughness:.8});for(const p of[-1,1]){const x=new it(new ri(.04,Ii.high-Ii.thick,Ii.deep-.1),n);x.position.set(p*(Ii.wide/2-.06),-.034-(Ii.high-Ii.thick)/2,0),x.receiveShadow=!0,this.scene.add(x)}const s=new it(new Yn(9,4.4),new un({color:"#2b3668",roughness:.96,emissive:"#0d1326",emissiveIntensity:1}));s.position.set(0,1.2,mw),s.receiveShadow=!0,this.scene.add(s);const a=new it(new Yn(9,6),new un({color:"#0d1122",roughness:.9}));a.rotation.x=-Math.PI/2,a.position.set(0,-.73,1.6),a.receiveShadow=!0,this.scene.add(a);const r=new jn,o=new it(new ri(.2,.014,.145),new un({color:"#27408f",roughness:.55})),l=new it(new ri(.194,.01,.141),new un({color:"#e9e4d8",roughness:.9}));o.position.y=.007,l.position.set(.002,.0072,.003),r.add(o,l),r.position.set(.05,0,.1),r.rotation.y=-.22;const c=new un({color:"#ded8cc",roughness:.42,side:Nn}),h=new jn,d=new it(new wl(.04,.035,.088,40,1,!0),c),u=new it(new Ir(.035,40),c),f=new it(new Ir(.038,40),new un({color:"#2a1a12",roughness:.25})),g=new it(new wd(.024,.006,12,28,Math.PI),c);d.position.y=.044,u.rotation.x=Math.PI/2,u.position.y=5e-4,f.rotation.x=-Math.PI/2,f.position.y=.07,g.rotation.z=-Math.PI/2,g.position.set(.04,.046,0),h.add(d,u,f,g),h.position.set(.47,0,-.14),h.rotation.y=.5;for(const p of[r,h])p.traverse(x=>{x.castShadow=!0,x.receiveShadow=!0}),this.scene.add(p);this.scene.add(new Pm("#b4bde0","#14121c",.5));const b=new Lh("#c3ccff",.55);b.position.set(-1.6,2.2,.5),this.scene.add(b);const m=new Lh("#d9dcee",.24);m.position.set(.9,.8,2),this.scene.add(m)}contact(){const e=new it(new Yn(.3,.3),new Kn({map:Qf(),color:"#000000",transparent:!0,opacity:.62,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}));e.rotation.x=-Math.PI/2,e.position.set(Ni.x,8e-4,Ni.z),e.renderOrder=1,this.scene.add(e)}stand(e){for(const x of Ps){const y=e.getObjectByName(Ro[x].bone);if(!y)throw new Error(`the model has no bone called ${Ro[x].bone}`);this.bones[x]=y,this.rest[x]=y.quaternion.clone()}e.traverse(x=>{const y=x;y.isMesh&&(y.castShadow=!0,y.receiveShadow=!0,y.frustumCulled=!1)}),this.events.view&&e.traverse(x=>{if(!(x instanceof it))return;const y=x.material;if(y instanceof un){const v=Math.max(y.color.r,y.color.g,y.color.b);y.roughness=v>.6?.42:v<.05?.6:.38,y.metalness=0}}),e.updateMatrixWorld(!0);const t=this.bones.roll,n=[],s=new N;e.traverse(x=>{const y=x;if(!y.isMesh||!Sw(y,"5_wrist_pitch"))return;const v=y.material;if(v.name==="Level 6"){const S=y.geometry.getAttribute("position");for(let _=0;_<S.count;_+=1)y.getVertexPosition(_,s),t.worldToLocal(y.localToWorld(s)),n.push(s.x,s.y,s.z);const T=v.clone();y.material=T,this.lit.push(T),this.spill.push(.06)}else if(v.name==="Level 1"){const S=v.clone();y.material=S,this.lit.push(S),this.spill.push(.06)}});const a=yw(n)||{middle:new N(0,.068,0),out:new N(0,1,0),front:.004,across:.083},r=a.across,o=new St;o.position.copy(a.middle).addScaledVector(a.out,a.front),o.quaternion.setFromUnitVectors(new N(0,1,0),a.out),t.add(o),this.face=o,e.updateMatrixWorld(!0);const l=new N(0,1,0).transformDirection(o.matrixWorld);e.rotation.y=Math.atan2(l.z,l.x)-Co,e.updateMatrixWorld(!0);const c=e.getObjectByName("0_base")||e,h=new kn().setFromObject(c),d=h.getCenter(new N);e.position.set(Ni.x-d.x,-h.min.y,Ni.z-d.z),e.updateMatrixWorld(!0),this.scene.add(e);const u=new It({uniforms:{leds:{value:this.leds},across:{value:r}},vertexShader:"varying vec2 at; void main() { at = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",fragmentShader:`
        uniform vec3 leds[${tn}];
        uniform float across;
        varying vec2 at;
        void main() {
          float r = length(at) / across;
          float round = (atan(at.x, at.y) / 6.28318530718 + 1.0) * ${tn}.0;
          int a = int(mod(floor(round), ${tn}.0));
          int b = int(mod(floor(round) + 1.0, ${tn}.0));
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
        }`,transparent:!0,premultipliedAlpha:!0,depthWrite:!1,side:Nn,toneMapped:!1}),f=new it(new Tl(r*.14,r,96,1),u);f.rotation.x=-Math.PI/2,f.position.y=.0012,f.renderOrder=2,o.add(f);const g=new Ad("#ffffff",0,4.5,1.02,.85,2);g.position.set(0,.014,0);const b=new St;b.position.set(0,1,0),o.add(g,b),g.target=b,g.castShadow=!0,g.shadow.mapSize.setScalar(2048),g.shadow.camera.near=.03,g.shadow.camera.far=4.5,g.shadow.bias=-6e-4,g.shadow.normalBias=.004,g.shadow.radius=3.5,this.spot=g;const m=new Lm("#ffffff",0,3,2);m.position.set(0,.3,0),o.add(m),this.bounce=m;const p=new wb(new bm({map:Qf(),color:"#ffffff",transparent:!0,opacity:0,blending:yr,depthWrite:!1}));p.scale.setScalar(.46),p.position.set(0,.012,0),p.renderOrder=3,o.add(p),this.halo=p,this.move(0),e.updateMatrixWorld(!0)}}function yw(i){const e=i.length/3;if(e<12)return null;const t=new N;for(let f=0;f<i.length;f+=3)t.x+=i[f],t.y+=i[f+1],t.z+=i[f+2];t.divideScalar(e);const n=[[0,0,0],[0,0,0],[0,0,0]];for(let f=0;f<i.length;f+=3){const g=[i[f]-t.x,i[f+1]-t.y,i[f+2]-t.z];for(let b=0;b<3;b+=1)for(let m=0;m<3;m+=1)n[b][m]+=g[b]*g[m]}const s=(f,g)=>f.map(b=>b[0]*g[0]+b[1]*g[1]+b[2]*g[2]),a=(f,g)=>{let b=g;for(let m=0;m<80;m+=1){const p=s(f,b),x=Math.hypot(p[0],p[1],p[2])||1;b=p.map(y=>y/x)}return b},r=a(n,[.31,.57,.76]),o=s(n,r).reduce((f,g,b)=>f+g*r[b],0),l=a(n.map((f,g)=>f.map((b,m)=>b-o*r[g]*r[m])),[.73,-.21,.65]),c=new N().fromArray(r).cross(new N().fromArray(l)).normalize();if(!(c.lengthSq()>.5))return null;c.dot(t)<0&&c.negate();let h=0,d=0;const u=new N;for(let f=0;f<i.length;f+=3){u.set(i[f],i[f+1],i[f+2]).sub(t);const g=u.dot(c);h=Math.max(h,g),d=Math.max(d,u.addScaledVector(c,-g).length())}return d>.02?{middle:t,out:c,front:h,across:d}:null}function Sw(i,e){for(let t=i;t;t=t.parent)if(t.name===e)return!0;return!1}function Zf(){const i=document.createElement("canvas");i.width=1024,i.height=512;const e=i.getContext("2d");if(e){e.fillStyle="#c9a88a",e.fillRect(0,0,i.width,i.height);let n=91;const s=()=>(n=n*16807%2147483647,n/2147483647);for(let a=0;a<520;a+=1){const r=s()*i.height,o=.6+s()*2.6,l=s();e.fillStyle=l>.5?`rgba(255, 236, 214, ${.03+s()*.07})`:`rgba(74, 44, 24, ${.03+s()*.09})`,e.fillRect(0,r,i.width,o)}for(let a=0;a<26;a+=1){e.strokeStyle=`rgba(66, 38, 20, ${.06+s()*.08})`,e.lineWidth=.8+s()*1.4;const r=s()*i.height,o=(s()-.5)*18;e.beginPath(),e.moveTo(0,r),e.bezierCurveTo(i.width*.3,r+o,i.width*.7,r-o,i.width,r+o*.4),e.stroke()}}const t=new ds(i);return t.colorSpace=Lt,t.anisotropy=8,t}function Qf(){const i=document.createElement("canvas");i.width=128,i.height=128;const e=i.getContext("2d");if(e){const n=e.createRadialGradient(64,64,0,64,64,64);n.addColorStop(0,"rgba(255, 255, 255, 0.9)"),n.addColorStop(.22,"rgba(255, 255, 255, 0.42)"),n.addColorStop(.55,"rgba(255, 255, 255, 0.1)"),n.addColorStop(1,"rgba(255, 255, 255, 0)"),e.fillStyle=n,e.fillRect(0,0,128,128)}const t=new ds(i);return t.colorSpace=Lt,t}const e0={pitch:"head_pitch",roll:"head_roll",yaw:"base_yaw",shoulder:"shoulder",elbow:"elbow"},Mw=4096/(2*Math.PI),ww=2048,ep={yellow:[1,.8,0],red:[1,0,0],green:[0,1,.12],blue:[0,.22,1],cyan:[0,.9,1],purple:[.62,0,1],orange:[1,.34,0],pink:[1,.22,.42],white:[1,.88,.72],warm:[1,.55,0]},wc=5;function Tw(i,e=Qm){const t=Array.isArray(i.name)?i.name:[],n=Array.isArray(i.position)?i.position:[],s=Ps.map(r=>{const o=t.indexOf(e0[r]),l=o>=0?n[o]:void 0;return typeof l=="number"&&Number.isFinite(l)?ww+l*Mw:null});return Zm(s.map((r,o)=>r===null?0:r-e[o])).map((r,o)=>s[o]===null?null:r)}function tp(i,e,t){const n=t??ep[String(i.colour)]??ep.warm,s=Math.min(wc,Math.max(1,Number(i.level)||wc)),a=i.on===!1?0:.25+.75*(s-1)/(wc-1),r=n.map(o=>(o*a)**(1/2.2));for(let o=0;o<tn;o+=1)e.set(r,o*3)}class Ew{stage;office;joined=!1;asked=[...Oi];ring=new Float32Array(tn*3);currentLight={on:!0,colour:"warm",level:3};accent;stand=[...Qm];heard=0;constructor(e,t,n){this.office=new vM(e),this.stage=new xw(e,{onError:t,view:this.office,onModel:n}),this.stage.setSound(!1),tp(this.currentLight,this.ring),this.stage.hold(this.asked,this.ring)}load(e){return this.stage.load(e,this.office.loader)}joints(e){const t=Tw(e,this.stand);this.asked=this.asked.map((n,s)=>t[s]??n),this.heard=performance.now(),this.joined=!0,this.stage.hold(this.asked,this.ring)}limits(e){for(const t of Array.isArray(e.joints)?e.joints:[]){const n=Ps.findIndex(s=>e0[s]===t?.name);(Ps[n]==="shoulder"||Ps[n]==="elbow")&&typeof t.stand=="number"&&t.stand>0&&t.stand<4096&&(this.stand[n]=t.stand)}}light(e){this.currentLight=e,tp(e,this.ring,this.accent),this.stage.hold(this.asked,this.ring)}matchRing(e){this.accent=e?[1,3,5].map(t=>(parseInt(e.slice(t,t+2),16)/255)**2.2):void 0,this.light(this.currentLight)}age(){const e=this.heard?(performance.now()-this.heard)/1e3:1/0;return this.joined=e<1,e}said(){return[...this.asked]}ringNow(){return Array.from(this.ring.slice(0,3))}drawn(){return this.stage.drawn()}}const Fn={id:"lamp",name:"Lamp",head:"wrist_roll",model:"lamp.glb",skinSlots:{shell:["Level 1"]},matchRing:(i,e)=>i.matchRing(e),create:(i,e,t)=>new Ew(i,e,t)},np=`
varying vec3 shellPosition;
varying vec3 shellNormal;
`,Aw=i=>{i.vertexShader=np+i.vertexShader.replace("#include <begin_vertex>",`
    #include <begin_vertex>
    shellPosition = position;
    shellNormal = normal;
  `),i.fragmentShader=np+i.fragmentShader.replace("#include <map_fragment>",`
    vec3 weights = pow(abs(normalize(shellNormal)), vec3(6.0));
    weights /= dot(weights, vec3(1.0));
    vec3 p = shellPosition * 8.0;
    diffuseColor.rgb *= weights.x * texture2D(map, p.zy).rgb
                      + weights.y * texture2D(map, p.xz).rgb
                      + weights.z * texture2D(map, p.xy).rgb;
  `)};function Rw(i,e){const t=new Set;i.traverse(a=>{if(a instanceof it)for(const r of Array.isArray(a.material)?a.material:[a.material])r instanceof un&&e.includes(r.name)&&t.add(r)});const n=[...t].map(a=>({mat:a,color:a.color.clone(),map:a.map,roughness:a.roughness,metalness:a.metalness,onBeforeCompile:a.onBeforeCompile}));let s;return a=>{s?.dispose(),s=void 0,a&&(s=new ds(a.canvas),s.colorSpace=Lt,s.wrapS=s.wrapT=Jn);for(const{mat:r,color:o,...l}of n)a&&s?(r.color.set(16777215),r.map=s,r.metalness=a.metalness,r.roughness=a.roughness,r.onBeforeCompile=Aw):(Object.assign(r,l),r.color.copy(o)),r.needsUpdate=!0}}function Cw(i,e,t,n){const s=[];e.traverse(o=>{o instanceof it&&s.push(o)});let a;i.addEventListener("pointerdown",o=>{a=o.isPrimary&&o.button===0?o:void 0});const r=o=>!a||a.pointerId!==o.pointerId||Math.hypot(a.clientX-o.clientX,a.clientY-o.clientY)>5;i.addEventListener("pointermove",o=>{r(o)&&(a=void 0)}),i.addEventListener("pointercancel",()=>{a=void 0}),i.addEventListener("pointerup",o=>{if(r(o))return;a=void 0;const l=i.getBoundingClientRect(),c=new Ee(2*(o.clientX-l.left)/l.width-1,1-2*(o.clientY-l.top)/l.height),h=new Pd;h.setFromCamera(c,t);for(const u of s)u instanceof Es&&u.computeBoundingSphere();const[d]=h.intersectObjects(s,!1);d&&i.dispatchEvent(new CustomEvent("mirror:lamp-pick",{cancelable:!0,detail:{hit:d,pointer:o}}))&&n(o)})}const t0=28;function n0(i,e){return typeof i!="string"?e:i.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g,"").slice(0,t0).replace(/[\ud800-\udbff]$/,"").trim()||e}function Pw(i,e,t){let n;try{n=JSON.parse(i??"{}")}catch{}return{match:n?.match===!0,name:n0(n?.name,t),skin:e.includes(n?.skin)?n.skin:"original"}}const Dw="arcade",Lw="Arcade",Iw="pixel",Nw=["#141b46","#00c5dc","#ff6090","#ffda51","#fdf2c0"],Fw=.08,Uw=.36,Ow=7,kw={id:Dw,name:Lw,pattern:Iw,colors:Nw,metalness:Fw,roughness:Uw,seed:Ow},Bw="carrara",zw="Carrara",Gw="veins",Hw=["#f3f1eb","#879394","#b6b6b3","#bf9959"],Vw=.05,Ww=.25,qw=5,Xw={id:Bw,name:zw,pattern:Gw,colors:Hw,metalness:Vw,roughness:Ww,seed:qw},jw="graffiti",Kw="Graffiti",$w="spray",Yw=["#352164","#06c6b2","#f44c92","#f9ed58","#fff7ec"],Jw=.06,Zw=.43,Qw=8,e3={id:jw,name:Kw,pattern:$w,colors:Yw,metalness:Jw,roughness:Zw,seed:Qw},t3="loom",n3="Loom",i3="weave",s3=["#4c1539","#dc5a69","#ffbe67","#fbe4b4"],a3=0,r3=.83,o3=17,l3={id:t3,name:n3,pattern:i3,colors:s3,metalness:a3,roughness:r3,seed:o3},c3="nebula",h3="Nebula",d3="stars",u3=["#110d39","#4934ae","#a343a4","#397eba","#fffbca"],f3=.22,p3=.28,m3=9,g3={id:c3,name:h3,pattern:d3,colors:u3,metalness:f3,roughness:p3,seed:m3},b3="porcelain",_3="Porcelain",v3="petals",x3=["#fffaea","#174b99","#198787","#f29c45"],y3=.02,S3=.21,M3=11,w3={id:b3,name:_3,pattern:v3,colors:x3,metalness:y3,roughness:S3,seed:M3},T3="prism",E3="Prism",A3="foil",R3=["#9deded","#f9aad9","#fff1b5","#9deded","#b6a6fd"],C3=.42,P3=.17,D3=10,L3={id:T3,name:E3,pattern:A3,colors:R3,metalness:C3,roughness:P3,seed:D3},I3="sunset-73",N3="Sunset 73",F3="stripes",U3=["#ed5718","#992e1a","#ff8526","#ffc550","#fff0bb"],O3=.09,k3=.32,B3=6,z3={id:I3,name:N3,pattern:F3,colors:U3,metalness:O3,roughness:k3,seed:B3},G3="terrazzo",H3="Terrazzo",V3="chips",W3=["#ffeace","#e4664f","#266970","#18324a","#eaaa41","#f9f9eb"],q3=0,X3=.54,j3=29,K3={id:G3,name:H3,pattern:V3,colors:W3,metalness:q3,roughness:X3,seed:j3},$3="tide",Y3="Tide",J3="waves",Z3=["#123551","#59b8ba","#fcf4d9","#2c7691"],Q3=.13,eT=.34,tT=18,nT={id:$3,name:Y3,pattern:J3,colors:Z3,metalness:Q3,roughness:eT,seed:tT},iT="titanium",sT="Titanium",aT="brushed",rT=["#9da9b2","#e0e7ea","#69747c"],oT=.81,lT=.32,cT=3,hT={id:iT,name:sT,pattern:aT,colors:rT,metalness:oT,roughness:lT,seed:cT},dT="walnut",uT="Walnut",fT="grain",pT=["#7b452f","#3e2118","#ac6b48","#502517","#de9a61"],mT=0,gT=.49,bT=4,_T={id:dT,name:uT,pattern:fT,colors:pT,metalness:mT,roughness:gT,seed:bT},vT=["chips","brushed","grain","veins","stripes","pixel","spray","stars","foil","petals","waves","weave"],ip=i=>typeof i=="number"&&i>=0&&i<=1;function xT(i){const e=new Set(["original"]);return i.filter(t=>{const n=t;return typeof n?.id!="string"||!/^[a-z0-9-]+$/.test(n.id)||e.has(n.id)||typeof n.name!="string"||!n.name.trim()||n.name.length>24||!n.pattern||!vT.includes(n.pattern)||!Number.isSafeInteger(n.seed)||!ip(n.roughness)||!ip(n.metalness)||!Array.isArray(n.colors)||n.colors.length<3||n.colors.length>8||!n.colors.every(s=>typeof s=="string"&&/^#[0-9a-f]{6}$/i.test(s))?!1:(e.add(n.id),!0)})}const Po=xT(Object.values([kw,Xw,e3,l3,g3,w3,L3,z3,K3,nT,hT,_T]));function sp(i,e=512){const t=document.createElement("canvas");t.width=t.height=e;const n=t.getContext("2d");n.scale(e/512,e/512);let s=i.seed;const a=()=>(s=Math.imul(1664525,s)+1013904223>>>0)/4294967296,r=i.colors;n.fillStyle=r[0],n.fillRect(0,0,512,512);const o=Math.PI*2,l=d=>r[1+d%(r.length-1)],c=(d,u,f)=>{n.beginPath(),n.arc(d,u,f,0,o),n.fill()};function h(d){const u=s;for(const f of[-512,0,512])for(const g of[-512,0,512])s=u,n.save(),n.translate(f,g),d(),n.restore()}switch(i.pattern){case"brushed":case"grain":case"veins":{const d=i.pattern==="grain",u=i.pattern==="brushed";h(()=>{for(let f=0;f<(u?650:d?135:18);f++){const g=a()*512;n.strokeStyle=l(f),n.lineWidth=u?1:1+a()**4*9,n.globalAlpha=.08+a()*.45,n.beginPath();for(let b=0;b<=512;b+=u?512:4){const m=o*b/512,p=17*Math.sin(m+g*.012)+4*Math.sin(3*m+g*.03),x=u?0:d?p:-b+2*p+3*Math.sin(13*m)+a()*6;n.lineTo(b,g+x)}n.stroke()}});break}case"foil":{const d=n.createLinearGradient(0,0,256,256);[...r,r[0]].forEach((u,f)=>d.addColorStop(f/r.length,u));for(let u=0;u<2;u++)for(let f=0;f<2;f++)n.save(),n.translate(u*512,f*512),n.scale(u?-1:1,f?-1:1),n.fillStyle=d,n.fillRect(0,0,256,256),n.restore();break}case"stripes":r.slice(1).forEach((d,u)=>{n.strokeStyle=d,n.lineWidth=34,n.beginPath();for(let f=0;f<=512;f+=4)n.lineTo(f,136+34*u+65*Math.sin(o*f/512));n.stroke()});break;case"pixel":for(let d=0;d<16;d++)for(let u=0;u<16;u++){const f=(d+Math.round(2*Math.sin(o*u/16))+16)%8;n.fillStyle=l(f),(f<3||a()<.14)&&n.fillRect(32*u,32*d,32,32)}break;case"stars":h(()=>{for(let d=0;d<14;d++){const u=a()*512,f=u+a()*170-85,g=n.createRadialGradient(u,f,0,u,f,165);g.addColorStop(0,l(d%(r.length-2))+"dd"),g.addColorStop(1,r[0]+"00"),n.fillStyle=g,c(u,f,165)}n.fillStyle=r.at(-1);for(let d=0;d<320;d++){const u=a()*512,f=a()*512;c(u,f,1+3*a()**4),d<8&&(n.fillRect(u-9,f-1,18,2),n.fillRect(u-1,f-9,2,18))}});break;case"spray":h(()=>{for(let d=0;d<13;d++){n.save(),n.translate(a()*512,a()*512),n.rotate(a()*o),n.lineCap="round",n.lineWidth=6+a()*24,n.fillStyle=n.strokeStyle=l(d),n.beginPath(),n.moveTo(-120,20),n.lineTo(26,-60),n.lineTo(-20,35),n.quadraticCurveTo(60,-30,140,10),n.stroke();for(let u=0;u<55;u++)c(a()*190-95,a()*100-50,a()*4);n.restore()}});break;case"petals":for(let d=0;d<16;d++){n.save(),n.translate(64+d%4*128,64+Math.floor(d/4)*128),n.rotate(a()*o),n.fillStyle=l(d%2);for(let u=0;u<6;u++)n.rotate(o/6),n.beginPath(),n.ellipse(34,0,19+a()*8,9+a()*6,.18,0,o),n.fill();n.fillStyle=r.at(-1),c(0,0,10),n.restore()}break;case"waves":for(let d=0;d<=9;d++)for(let u=-1;u<=4;u++){const f=128*u+64*(d%2),g=64*d;n.fillStyle=r[0],c(f,g,84),n.lineWidth=5;for(let b=0;b<7;b++)n.strokeStyle=l(b),n.beginPath(),n.arc(f,g,78-b*11,Math.PI,o),n.stroke()}break;case"weave":for(let d=0;d<512;d+=8)for(let u=0;u<512;u+=8){const f=(u+d)%16===0,g=(f?u:d)%128;g>=80||(n.fillStyle=l(g<48?0:g<64?1:2),n.fillRect(u,d,f?6:8,f?8:6))}break;case"chips":for(let d=0;d<300;d++){n.save();const u=3+a()**2*17;n.translate(u+a()*(512-2*u),u+a()*(512-2*u)),n.rotate(a()*Math.PI),n.fillStyle=r[1+d%(r.length-1)],n.beginPath(),n.moveTo(-u,-u*.23),n.lineTo(.4*u,-.7*u),n.lineTo(u,.3*u),n.lineTo(-.55*u,.8*u),n.fill(),n.restore()}}return t}function yT(i,e,t){const n="mirror.customize.v1."+Fn.id,s=document.querySelector("#customize-body"),a=document.querySelector("#lamp-name");s.innerHTML=`
    <label for="display-name">Display name</label>
    <input id="display-name" maxlength="${t0}" autocomplete="off" dir="auto" aria-describedby="name-help">
    <small id="name-help">Your wake word stays the same.</small>
    <div class="finish-label">Skin <button type="button">Original</button></div>
    <div class="finishes" role="group" aria-label="Robot skin"></div>
    <label class="match-ring"><input type="checkbox"> Match ring to skin</label>
    <small role="status">Saved here for the 3D robot only.</small>`;const r=s.querySelector("input"),o=s.querySelector("[role=status]"),l=s.querySelector(".finishes");let c=null;const h=()=>{o.textContent="Storage unavailable. Changes last until you reload."};try{c=localStorage.getItem(n)}catch{h()}const d=Pw(c,Po.map(v=>v.id),Fn.name),u=()=>{try{localStorage.setItem(n,JSON.stringify(d))}catch{h()}},f=(v=!0)=>{e(),v&&(r.focus(),r.select())};a.onclick=()=>f(),a.title="Customize your robot",a.dir="auto",a.textContent=r.value=d.name,r.placeholder=Fn.name,r.oninput=()=>{a.textContent=d.name=n0(r.value,Fn.name),u()},r.onblur=()=>{r.value=d.name},r.onkeydown=v=>{v.key==="Enter"&&!v.isComposing&&r.blur()};let g;const b=s.querySelector("[type=checkbox]");b.parentElement.hidden=!t,b.checked=d.match;function m(){const v=Po.find(S=>S.id===d.skin);b.disabled=!v,t?.(d.match?v?.colors[1]:void 0)}b.onchange=()=>{d.match=b.checked,m(),u()};const p=new Map;function x(v){const S=Po.find(T=>T.id===v);d.skin=v;for(const[T,_]of p)_.setAttribute("aria-pressed",String(T===v));m(),g?.(S&&{...S,canvas:sp(S)})}const y=s.querySelector("button");y.onclick=()=>{x("original"),u()},p.set("original",y);for(const v of Po){const S=v.id,T=document.createElement("button");T.type="button";const _=sp(v,96);_.className="finish-swatch",T.append(_,v.name),T.onclick=()=>{x(S),u()},l.append(T),p.set(S,T)}return x(d.skin),(v,S)=>{g=Rw(v,Fn.skinSlots.shell),x(d.skin),Cw(i,v,S,T=>f(T.pointerType==="mouse")),i.dispatchEvent(new CustomEvent("mirror:model",{detail:{model:v,camera:S}}))}}const i0="mirror.layout.3",zh=i=>document.getElementById("fold-"+i),s0=()=>["side","messages"].map(i=>document.getElementById(i)),Xo=i=>Array.from(i.querySelectorAll(":scope > details"));let Gh=()=>{};function a0(){return s0().flatMap((i,e)=>Xo(i).map(t=>({id:t.id.slice(5),side:e,closed:t.hidden,folded:!t.open})))}function r0(){try{localStorage.setItem(i0,JSON.stringify(a0()))}catch{}}function ha(){r0(),Gh()}function Fd(i){const e=zh(i);e&&(document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,document.getElementById("panel-menu").hidePopover(),e.hidden=!1,e.open=!0,ha(),e.scrollIntoView({block:"nearest"}))}function ST(i){const[e,t]=s0(),n=[...Xo(e),...Xo(t)],s=document.getElementById("panel-menu"),a=new Map,r=a0();function o(c){const h=c.filter(d=>n.includes(zh(d.id)));for(const[d,u]of r.entries()){if(h.some(b=>b.id===u.id))continue;const f=r.slice(0,d).reverse().find(b=>b.side===u.side&&h.some(m=>m.id===b.id&&m.side===u.side)),g=f?h.findIndex(b=>b.id===f.id)+1:0;h.splice(g,0,u)}for(const d of h){const u=zh(d.id);(d.side===1?t:e).append(u),u.open=!d.folded,u.hidden=!!d.closed}}try{const c=localStorage.getItem(i0),h=localStorage.getItem("mirror.layout.2"),d=JSON.parse(c??h??localStorage.getItem("mirror.layout.1")??"[]"),u=["learn","camera","sound","lamp","customize","topics","publish"],f=d.length===u.length&&d.every((g,b)=>g.id===u[b]&&g.side===+(b>=3)&&!g.closed&&g.folded===b>=5);o(!c&&f?[]:c||h?d:d.filter(g=>g.id!=="learn"&&g.id!=="customize"))}catch{}window.addEventListener("pagehide",r0);const l=document.createElement("button");l.textContent="Reset layout",l.onclick=()=>{o(r.slice()),document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,e.scrollTop=t.scrollTop=0,ha(),s.hidePopover()},s.append(l),Gh=()=>{for(const[d,u]of a)u.checked=!d.hidden;const c=!document.getElementById("panels").hidden,h=document.getElementById("inspect");h.setAttribute("aria-expanded",String(c)),h.querySelector("span").textContent=c?"Hide all panes":"Show all panes",i()};for(const c of n){const h=c.querySelector("summary"),d=h.firstChild.textContent.trim(),u=document.createElement("label"),f=document.createElement("input");f.type="checkbox",u.className="pane-switch",u.append(d,f),s.append(u),a.set(c,f),f.onchange=()=>{f.checked?Fd(c.id.slice(5)):(c.hidden=!0,ha())},c.ontoggle=ha,h.title="Drag to rearrange · Alt + arrow keys to move",h.onkeydown=g=>{if(!g.altKey||!g.key.startsWith("Arrow"))return;g.preventDefault();const b=c.parentElement;g.key==="ArrowLeft"&&e.append(c),g.key==="ArrowRight"&&t.append(c),g.key==="ArrowUp"&&c.previousElementSibling&&b.insertBefore(c,c.previousElementSibling),g.key==="ArrowDown"&&c.nextElementSibling&&c.nextElementSibling.after(c),h.focus(),ha()},h.onpointerdown=g=>{if(g.button||!g.isPrimary)return;const b=h.getBoundingClientRect(),m=document.createElement("div");m.className="drag-label",m.textContent=d;let p,x;const y=()=>{h.onpointermove=h.onpointerup=h.onpointercancel=null,m.remove(),c.classList.remove("moving"),document.querySelector(".drop-before")?.classList.remove("drop-before"),document.querySelector(".drop-end")?.classList.remove("drop-end")};h.setPointerCapture(g.pointerId),h.onpointercancel=y,h.onpointermove=v=>{!p&&Math.hypot(v.clientX-g.clientX,v.clientY-g.clientY)<6||(c.classList.add("moving"),m.isConnected||document.body.append(m),m.style.cssText=`position:fixed;width:${b.width}px;left:${v.clientX-g.clientX+b.left}px;top:${v.clientY-g.clientY+b.top}px`,x?.classList.remove("drop-before"),p?.classList.remove("drop-end"),p=v.clientX<innerWidth/2?e:t,x=Xo(p).find(S=>{const T=S.getBoundingClientRect();return!S.hidden&&S!==c&&v.clientY<T.top+T.height/2}),x?x.classList.add("drop-before"):p.classList.add("drop-end"))},h.onpointerup=()=>{if(y(),!p)return;const v=S=>S.preventDefault();h.addEventListener("click",v,{once:!0}),setTimeout(()=>h.removeEventListener("click",v),0),p.insertBefore(c,x??null),ha()}}}Gh()}function MT(i,e,t){let n;i.addEventListener("pointerdown",s=>{n=s.isPrimary&&s.button===0?s:void 0}),i.addEventListener("pointercancel",()=>{n=void 0}),i.addEventListener("pointermove",s=>{n&&Math.hypot(s.clientX-n.clientX,s.clientY-n.clientY)>5&&(n=void 0)}),i.addEventListener("click",s=>{const a=n;if(n=void 0,!a||Math.hypot(s.clientX-a.clientX,s.clientY-a.clientY)>5||e.state.phase!=="open"||e.info?.name!=="simulated lamp-bridge"||![...e.services.values()].some(o=>o.name==="sim/sense"))return;const r=i.getBoundingClientRect();t(2*(s.clientX-r.left)/r.width-1,1-2*(s.clientY-r.top)/r.height)&&e.call("sim/sense",{sense:"touch",value:"pet"}).catch(o=>e.onStatus?.(2,String(o)))})}const wT="foxglove.websocket.v1",ap=1,TT=3,ET=2,rp=5e3,AT=1e3,RT=3e4,CT=50,op=3e4,PT=3e3,DT="the lamp turned this page down: it takes only its own page, opened at its own address or name and port, and pages on this computer",LT=3e4,IT=new TextDecoder,Tc=new TextEncoder,lp=i=>{const e=IT.decode(i);try{return JSON.parse(e)}catch{return e}};class NT{url;info=null;state={phase:"connecting"};channels=new Map;services=new Map;onState=()=>{};onChannels=()=>{};onServices=()=>{};onStatus=()=>{};onMessage=()=>{};onRefused=()=>{};socket=null;wanted=new Map;overheard=new Map;subscriptions=new Map;byTopic=new Map;published=new Map;pending=new Map;nextId=1;retries=0;turnedDown=0;taken=!1;attempt=0;timer=0;now;sent=new Map;refusals=new Map;retryTimer=0;probe;constructor(e,t={}){this.url=e,this.now=t.now??(()=>performance.now()),this.probe=t.probe??FT,t.refused?this.setState({phase:"refused",why:t.refused}):this.open()}subscribe(e,t){let n=this.wanted.get(e);return n||this.wanted.set(e,n=new Set),n.add(t),this.bind(),()=>{const s=this.wanted.get(e);if(!s?.delete(t)||s.size>0)return;this.wanted.delete(e),this.refusals.delete(e)&&this.retryLater();const a=this.byTopic.get(e);a!==void 0&&(this.byTopic.delete(e),this.subscriptions.delete(a),this.send({op:"unsubscribe",subscriptionIds:[a]}))}}overhear(e,t){let n=this.overheard.get(e);return n||this.overheard.set(e,n=new Set),n.add(t),()=>{const s=this.overheard.get(e);s?.delete(t)&&s.size===0&&this.overheard.delete(e)}}reading(e){return(this.wanted.get(e)?.size??0)>0}refusalOf(e){const t=this.refusals.get(e);if(!t)return null;const n=this.now();return t.retriedAt&&n-t.retriedAt>rp?(this.refusals.delete(e),null):{why:t.why,retryInMs:t.retriedAt?0:Math.max(0,t.retryAt-n)}}channelOf(e){for(const t of this.channels.values())if(t.topic===e)return t}publish(e,t){const n=this.ready();if(!this.info?.capabilities.includes("clientPublish"))throw new Error("this bridge takes no messages (no clientPublish)");let s=this.published.get(e);s===void 0&&(s=this.nextId++,this.published.set(e,s),this.send({op:"advertise",channels:[{id:s,topic:e,encoding:"json",schemaName:this.channelOf(e)?.schemaName||"json"}]}),this.sentOn(e).advertise=this.now()),this.sentOn(e).publish=this.now();const a=Tc.encode(JSON.stringify(t)),r=new Uint8Array(5+a.length);r[0]=ap,new DataView(r.buffer).setUint32(1,s,!0),r.set(a,5),n.send(r)}call(e,t,n=LT){try{const s=this.ready();if(!this.info?.capabilities.includes("services"))throw new Error("this bridge offers no services");const a=[...this.services.values()].find(u=>u.name===e);if(!a)throw new Error(`the bridge has no service "${e}"`);const r=a.request?.encoding||this.info.supportedEncodings?.[0]||"json",o=this.nextId++,l=Tc.encode(r),c=Tc.encode(JSON.stringify(t)),h=new Uint8Array(13+l.length+c.length),d=new DataView(h.buffer);return h[0]=ET,d.setUint32(1,a.id,!0),d.setUint32(5,o,!0),d.setUint32(9,l.length,!0),h.set(l,13),h.set(c,13+l.length),new Promise((u,f)=>{const g=window.setTimeout(()=>{this.pending.delete(o),f(new Error(`no reply in ${Math.round(n/1e3)} s`))},n);this.pending.set(o,{resolve:u,reject:f,timer:g}),s.send(h)})}catch(s){return Promise.reject(s instanceof Error?s:new Error(String(s)))}}ready(){if(!this.socket||this.state.phase!=="open")throw new Error("not connected to the lamp");return this.socket}setState(e){this.state=e,this.onState(e)}open(){const e=this.attempt+=1;this.setState({phase:"connecting"});let t;try{t=new WebSocket(this.url,[wT])}catch(s){this.lost(s instanceof Error?s.message:String(s));return}t.binaryType="arraybuffer",this.socket=t;let n=!1;t.onopen=()=>{n=!0,this.taken=!0,this.retries=0,this.turnedDown=0,this.setState({phase:"open"})},t.onmessage=s=>{typeof s.data=="string"?this.text(s.data):s.data instanceof ArrayBuffer&&this.binary(s.data)},t.onclose=s=>{if(this.socket!==t)return;const a=s.reason||(s.code===1006?"no answer":`closed (${s.code})`);this.lost(a),!n&&!this.taken&&s.code===1006&&this.look(e)}}look(e){const t=new AbortController;let n=!1;const s=r=>{n||(n=!0,clearTimeout(a),t.abort(),e===this.attempt&&(this.turnedDown=r?this.turnedDown+1:0,this.turnedDown>=2&&this.refuse()))},a=window.setTimeout(()=>s(!1),PT);this.probe(this.url,t.signal).then(s,()=>s(!1))}refuse(){clearTimeout(this.timer),this.setState({phase:"refused",retryInMs:op,why:DT}),this.timer=window.setTimeout(()=>this.open(),op)}lost(e){this.socket=null,this.info=null,this.channels.clear(),this.services.clear(),this.subscriptions.clear(),this.byTopic.clear(),this.published.clear(),this.sent.clear(),this.refusals.clear(),clearTimeout(this.retryTimer);for(const n of this.pending.values())clearTimeout(n.timer),n.reject(new Error(`the connection was lost (${e})`));this.pending.clear(),this.onChannels(),this.onServices();const t=Math.min(5e3,500*2**this.retries);this.retries=Math.min(this.retries+1,4),this.setState({phase:"closed",retryInMs:t,why:e}),clearTimeout(this.timer),this.timer=window.setTimeout(()=>this.open(),t)}send(e){this.socket?.readyState===WebSocket.OPEN&&this.socket.send(JSON.stringify(e))}bind(){if(this.state.phase!=="open")return;const e=[],t=this.now();for(const n of this.wanted.keys()){if(this.byTopic.has(n))continue;const s=this.refusals.get(n);if(s&&!s.retriedAt&&s.retryAt>t)continue;const a=this.channelOf(n);if(!a)continue;const r=this.nextId++;this.byTopic.set(n,r),this.subscriptions.set(r,{topic:n,channel:a.id,heard:!1}),e.push({id:r,channelId:a.id}),this.sentOn(n).subscribe=t,s&&(s.retriedAt=t)}e.length&&this.send({op:"subscribe",subscriptions:e}),this.retryLater()}sentOn(e){let t=this.sent.get(e);return t||this.sent.set(e,t={}),t}retryLater(){clearTimeout(this.retryTimer),this.retryTimer=0;let e=1/0;for(const[t,n]of this.refusals)!n.retriedAt&&this.wanted.has(t)&&!this.byTopic.has(t)&&this.channelOf(t)&&(e=Math.min(e,n.retryAt));e!==1/0&&(this.retryTimer=window.setTimeout(()=>this.bind(),Math.max(CT,e-this.now())))}answer(e,t){const n=this.now(),s=h=>h!==void 0&&n-h<=rp;let a=/^channel (\d+)(?:: only json is taken, not .*| is advertised already| was not advertised)$/.exec(t);if(a){const h=Number(a[1]),d=[...this.published].find(([,u])=>u===h)?.[0];d!==void 0&&this.refusePublish(d,t,!0);return}if(a=/^a message on (.+) is not JSON$/.exec(t)){this.published.has(a[1])&&this.refusePublish(a[1],t,!1);return}if(a=/^there is no channel (\d+)$/.exec(t)){const h=Number(a[1]);for(const[d,u]of[...this.subscriptions])u.channel===h&&this.refuseSubscription(d,t);return}if(a=/^subscription (\d+) is in use already$/.exec(t)){this.refuseSubscription(Number(a[1]),t);return}if(/^\d+ subscriptions are held already, the most$/.test(t)){const h=[...this.subscriptions].filter(([,d])=>!d.heard).map(([d])=>d);h.length&&this.send({op:"unsubscribe",subscriptionIds:h});for(const d of h)this.refuseSubscription(d,t);return}let r="";for(const h of new Set([...this.wanted.keys(),...this.published.keys(),...this.sent.keys()]))t.startsWith(`${h}: `)&&h.length>r.length&&(r=h);if(!r)return;const o=this.sent.get(r)??{},l=this.byTopic.get(r),c=l!==void 0&&this.subscriptions.get(l)?.heard===!1;e>=2&&c&&s(o.subscribe)?this.refuseSubscription(l,t):e>=2&&this.published.has(r)&&s(o.advertise)?this.refusePublish(r,t,!0):e>=2&&c?this.refuseSubscription(l,t):e===1&&this.published.has(r)&&s(o.publish)&&this.refusePublish(r,t,!1)}refuseSubscription(e,t){const n=this.subscriptions.get(e);if(!n)return;this.subscriptions.delete(e),this.byTopic.get(n.topic)===e&&this.byTopic.delete(n.topic);const s=(this.refusals.get(n.topic)?.tries??0)+1,a=Math.min(RT,AT*2**(s-1));this.refusals.set(n.topic,{why:t,tries:s,retryAt:this.now()+a,retriedAt:0}),this.retryLater()}refusePublish(e,t,n){const s=this.published.get(e);n&&s!==void 0&&(this.published.delete(e),this.send({op:"unadvertise",channelIds:[s]})),this.onRefused(e,t)}text(e){let t;try{t=JSON.parse(e)}catch{return}switch(t.op){case"serverInfo":this.info={name:String(t.name??""),capabilities:Array.isArray(t.capabilities)?t.capabilities.map(String):[],supportedEncodings:Array.isArray(t.supportedEncodings)?t.supportedEncodings.map(String):void 0,sessionId:typeof t.sessionId=="string"?t.sessionId:void 0},this.onState(this.state);break;case"status":{const n=Number(t.level)||0,s=String(t.message??"");n>=1&&this.answer(n,s),this.onStatus(n,s);break}case"advertise":for(const n of t.channels??[])typeof n?.id=="number"&&typeof n.topic=="string"&&this.channels.set(n.id,n);this.bind(),this.onChannels();break;case"unadvertise":for(const n of t.channelIds??[]){const s=this.channels.get(n)?.topic;this.channels.delete(n);for(const[a,r]of this.subscriptions)r.channel===n&&(this.subscriptions.delete(a),this.byTopic.get(r.topic)===a&&this.byTopic.delete(r.topic));s!==void 0&&!this.channelOf(s)&&this.refusals.delete(s)}this.bind(),this.onChannels();break;case"advertiseServices":for(const n of t.services??[])typeof n?.id=="number"&&typeof n.name=="string"&&this.services.set(n.id,n);this.onServices();break;case"unadvertiseServices":for(const n of t.serviceIds??[])this.services.delete(n);this.onServices();break;case"serviceCallFailure":{const n=this.pending.get(Number(t.callId));if(!n)break;this.pending.delete(Number(t.callId)),clearTimeout(n.timer),n.reject(new Error(String(t.message??"the call failed")));break}}}binary(e){if(e.byteLength<1)return;const t=new DataView(e),n=t.getUint8(0);if(n===ap&&e.byteLength>=13){const s=this.subscriptions.get(t.getUint32(1,!0));if(!s)return;const a=t.getBigUint64(5,!0);s.heard=!0,this.refusals.delete(s.topic),this.onMessage(s.topic,a);const r=new Uint8Array(e,13),o=lp(r);for(const l of[...this.wanted.get(s.topic)??[],...this.overheard.get(s.topic)??[]])try{l(o,r.byteLength,a)}catch(c){console.error(`[mirror] a reader of ${s.topic} failed`,c)}}else if(n===TT&&e.byteLength>=13){const s=t.getUint32(5,!0),a=t.getUint32(9,!0),r=this.pending.get(s);if(!r||13+a>e.byteLength)return;this.pending.delete(s),clearTimeout(r.timer),r.resolve(lp(new Uint8Array(e,13+a)))}}}function FT(i,e){const t=i.replace(/^ws(s?):\/\//i,"http$1://");return fetch(t,{mode:"no-cors",cache:"no-store",signal:e}).then(()=>!0,()=>!1)}function UT(i,e){let t;function n(){if(t&&(t=void 0,i.state.phase==="open"))try{i.publish("sim/camera",{on:!1})}catch{}}function s(){const a=t;t=void 0,a?.stop()}return i.subscribe("sim/camera/source",a=>{const{source:r,id:o}=a;r==="webcam"&&t&&t.id===o?(t.active=!0,e("Webcam · this tab")):(t?.active&&s(),e(r==="webcam"?"Webcam · other tab (hidden)":r==="test-card"?"Simulator test card":"Camera off"))}),{start(a){const r=crypto.randomUUID();t={id:r,active:!1,stop:a},i.publish("sim/camera",{on:!0,id:r})},release:n,disconnected(){s(),e("")}}}const OT=200,cp=320,Ec=16e3,Hh=60,o0=i=>{let e="";for(let t=0;t<i.length;t+=32768)e+=String.fromCharCode(...i.subarray(t,t+32768));return btoa(e)};async function kT(i,e){const t=i.reduce((c,h)=>c+h.length,0);if(!t)return"";const n=new OfflineAudioContext(1,Math.min(Hh*Ec,Math.ceil(t*Ec/e)),Ec),s=n.createBuffer(1,t,e);let a=0;for(const c of i)s.copyToChannel(new Float32Array(c),0,a),a+=c.length;const r=n.createBufferSource();r.buffer=s,r.connect(n.destination),r.start();const o=(await n.startRendering()).getChannelData(0),l=new DataView(new ArrayBuffer(o.length*2));return o.forEach((c,h)=>l.setInt16(h*2,Math.round(Math.max(-1,Math.min(1,c))*32767),!0)),o0(new Uint8Array(l.buffer))}const BT=URL.createObjectURL(new Blob([`
  registerProcessor('mirror-tap', class extends AudioWorkletProcessor {
    process(inputs) { const one = inputs[0][0]; if (one) this.port.postMessage(one.slice()); return true; }
  });`],{type:"text/javascript"}));function zT(i,e,t,n,s,a){const r=y=>[...i.services.values()].some(v=>v.name===y),o=y=>y instanceof Error?y.message:String(y),l={camera:0,mic:0,speaker:0};let c=()=>{};const h=()=>{l.camera+=1,n?.release(),c(),c=()=>{}},d=async()=>{const y=l.camera+=1;let v=null;a?.("Waiting for camera…");try{v=await navigator.mediaDevices.getUserMedia({video:{width:640,height:480},audio:!1});const S=v;if(y!==l.camera){S.getTracks().forEach(L=>L.stop());return}c=()=>S.getTracks().forEach(L=>L.stop());const T=document.createElement("video");if(T.muted=!0,T.playsInline=!0,T.srcObject=v,await T.play(),y!==l.camera){v.getTracks().forEach(L=>L.stop());return}const _=document.createElement("canvas");_.width=cp,_.height=Math.round(cp*T.videoHeight/T.videoWidth)||240;const M=_.getContext("2d");let D=!1;n?.start(h);const A=window.setInterval(()=>{M.drawImage(T,0,0,_.width,_.height),!(D||i.state.phase!=="open")&&(D=!0,_.toBlob(L=>{(L?.arrayBuffer()??Promise.resolve(null)).then(F=>{if(!F||y!==l.camera||i.state.phase!=="open")return;const C=Date.now();i.publish("camera/jpeg",{timestamp:{sec:Math.floor(C/1e3),nsec:C%1e3*1e6},frame_id:"webcam",data:o0(new Uint8Array(F)),format:"jpeg"})}).finally(()=>{D=!1})},"image/jpeg",.7))},OT),R=v;c=()=>{window.clearInterval(A),R.getTracks().forEach(L=>L.stop()),T.srcObject=null}}catch(S){if(v?.getTracks().forEach(T=>T.stop()),y!==l.camera)return;h(),a?.(S instanceof DOMException&&S.name==="NotAllowedError"?"Camera blocked. Allow it in browser settings, then toggle the camera to retry.":"Camera unavailable. Check the connection and toggle the camera to retry."),t(`No camera: ${o(S)}`)}};let u=null;const f=()=>{l.speaker+=1,u&&(window.clearInterval(u.renew),u.unsubscribe(),u.stopLines(),u.context.close(),i.state.phase==="open"&&r("sim/speaker")&&i.call("sim/speaker",{on:!1}).catch(()=>{})),u=null},g=()=>{const y=l.speaker+=1,v=new AudioContext;v.resume().catch(()=>t("Allow sound in this tab to hear the simulator."));let S=null,T=Promise.resolve(),_=0,M=0;const D=F=>{if(M>=5)return;M+=1;const C=_;T=T.then(async()=>{if(C!==_||y!==l.speaker)return;const k=await i.call("sim/speech",{text:F},3e4);if(C!==_||y!==l.speaker)return;const z=Uint8Array.from(atob(k.pcm),j=>j.charCodeAt(0)),H=new DataView(z.buffer),J=v.createBuffer(1,Math.max(1,z.length>>1),k.rate),G=J.getChannelData(0);for(let j=0;j<z.length>>1;j+=1)G[j]=H.getInt16(j*2,!0)/32768;await new Promise(j=>{S=v.createBufferSource(),S.buffer=J,S.connect(v.destination),S.onended=()=>j(),S.start(),Bl("speaker",G,k.rate)})}).catch(k=>{y===l.speaker&&t(`Could not speak: ${o(k)}`)}).finally(()=>{M-=1})},A=()=>{_+=1,Bl("speaker",new Float32Array,0);try{S?.stop()}catch{}},R=i.subscribe("voice/said",F=>{const C=F;v.state==="running"&&typeof C?.text=="string"&&C.text.trim()&&C.finished!==!1&&D(C.text)}),L=()=>{y===l.speaker&&i.state.phase==="open"&&r("sim/speaker")&&i.call("sim/speaker",{on:v.state==="running"}).catch(()=>{})};v.onstatechange=L,L(),u={context:v,renew:window.setInterval(L,2e3),stopLines:A,unsubscribe:R}};let b,m;const p=()=>{l.mic+=1,b=void 0,s?.(0),m?.(),m=void 0,e.disabled=!0,e.hidden=!0};e.onclick=async()=>{if(!b||e.disabled)return;const y=l.mic;e.disabled=!0;try{const{parts:v,rate:S}=b(),T=await kT(v,S);if(y!==l.mic)return;if(!T){t("No sound came from the microphone.");return}const _=await i.call("sim/listen",{pcm:T},45e3);y===l.mic&&t(_.heard?"Heard: "+_.heard:"Heard no words.")}catch(v){y===l.mic&&t("Could not hear that: "+o(v))}finally{y===l.mic&&(e.disabled=!1)}};const x=async()=>{const y=l.mic+=1;let v=null,S=null;const T=()=>{v?.getTracks().forEach(_=>_.stop()),S&&S.state!=="closed"&&S.close()};try{if(v=await navigator.mediaDevices.getUserMedia({audio:!0,video:!1}),y!==l.mic){T();return}if(m=T,S=new AudioContext,await S.audioWorklet.addModule(BT),y!==l.mic||(await S.resume(),y!==l.mic))return;let _=[];const M=S.sampleRate;let D=0;const A=new AudioWorkletNode(S,"mirror-tap");A.port.onmessage=R=>{if(y===l.mic){if(Bl("mic",R.data,M),s){let L=0;for(const F of R.data)L+=F*F;s(Math.sqrt(L/R.data.length))}if(r("sim/listen")&&(_.push(R.data),D+=R.data.length,D>Hh*M)){const L=_.splice(0,Math.max(1,Math.floor(_.length/Hh)));for(const F of L)D-=F.length}}},S.createMediaStreamSource(v).connect(A),A.connect(S.destination),m=()=>{A.port.onmessage=null,_=[],T()},b=()=>{const R=_;return _=[],D=0,{parts:R,rate:M}},e.hidden=e.disabled=!r("sim/listen")}catch(_){if(y!==l.mic)return;p(),t(`No microphone: ${o(_)}`)}};return{discardMic:p,startMic(){x()},setCamera(y){y?d():h()},setSpeaker(y){y?r("sim/speech")&&g():f()}}}const GT={parts:[{title:"Light ring",about:"The LEDs set the colour and brightness around the face.",programs:["light"],node:"5_wrist_pitch",materials:["Level 6","Level 47","Level 28"],try:"light_colour"},{device:"camera",title:"Camera",about:"The lens sends pictures to programs that see the room.",programs:["camera","eyes"],node:"5_wrist_pitch",materials:["Level 13","Level 80","Level 3"],try:"camera/jpeg",readings:["room/presence"],simulation:{"Someone arrives":{sense:"people",value:"1"},"Someone leaves":{sense:"people",value:"0"}}},{title:"Touch pads",about:"A touch on the head becomes a control event.",programs:["controls"],node:"5_wrist_pitch",materials:["Level 1"],try:"controls/touch",readings:["controls/touch","controls/pet"]},{title:"Pitch",about:"Tilts the head up and down.",programs:["body"],node:"5_wrist_pitch",try:"body/mood"},{title:"Roll",about:"Leans the head from side to side.",programs:["body"],node:"4_wrist_roll",try:"body/mood"},{title:"Elbow",about:"Bends the arm in the middle.",programs:["body"],node:"3_elbow_pitch",try:"body/mood"},{title:"Shoulder",about:"Raises and lowers the arm from the base.",programs:["body"],node:"2_base_pitch",try:"body/mood"},{title:"Yaw",about:"Turns the robot left and right at the base.",programs:["body"],node:"1_base_yaw",try:"body/mood"},{device:"mic",title:"Microphones",about:"Pick up speech and sudden sounds. Try a clap.",programs:["mic1","mic2","ears"],node:"wrist_roll",offset:[0,-18],try:"ears/level",readings:["ears/level","ears/sudden"],simulation:{Clap:{sense:"hear",value:"clap"}}},{device:"speaker",title:"Speaker",about:"Plays speech and other sounds.",programs:["voice","speaker","speaker1","volume"],node:"0_base",offset:[-28,-12],try:"voice/say"},{title:"Air sensors",about:"Measure the temperature and humidity around the robot.",programs:["air"],node:"0_base",offset:[28,-12],try:"air/state",readings:["air/state"],simulation:{"Stuffy air":{sense:"air",value:"stuffy"},"Fresh air":{sense:"air",value:"fresh"}}}],fields:{"room/presence":{someone:{true:"Someone is here",false:"Nobody here"}},"ears/level":{level_db:"Room {value} dBFS"},"ears/sudden":{peak_db:"Last sudden sound {value} dBFS"},"controls/touch":{source:"Last touch from {value}"},"controls/pet":{contact_id:"Head pat #{value}"},"air/state":{feel:"{value}",co2_ppm:"CO₂ {value} ppm",temperature:"{value} °C",temperature_c:"{value} °C",humidity:"{value}% RH",humidity_pct:"{value}% RH",pm2_5:"PM2.5 {value} µg/m³"}},calls:{"voice/say":{label:"Say hi",request:{text:"Hi!"}},"body/mood":{label:"Nod",request:{gesture:"nod"}},light_colour:{label:"Light blue",request:{colour:"blue"}}},readers:{"mic1/audio":"ears","mic2/audio":"eyes","camera/image":"seen","ears/sudden":"expression","speaker1/play":"speaker"},watch:{"ears/sudden":"mic","ears/level":"mic","room/presence":"camera","controls/touch":"","air/state":""},topics:{"camera/jpeg":"A compressed picture from the camera","camera/image":"A frame for vision programs","body/joint_states":"The angle of each joint in radians","body/limits":"How far each joint can turn","body/gesture":"Which gesture began or ended","controls/state":"Touch, button and privacy switch positions","controls/touch":"A tap on the head","air/state":"Temperature, humidity and air readings","light/state":"The chosen colour and brightness","light/drawn":"The light showing right now","ears/level":"How loud the room sounds","ears/sudden":"A sharp sound such as a clap","mic1/audio":"Microphone samples for room sounds","mic2/audio":"Microphone samples for speech","mic2/sleep_audio":"Room sounds during sleep","speaker1/play":"Audio queued for playback","voice/heard":"Words the robot heard","voice/said":"Words the robot spoke","voice/state":"What the voice program is doing","voice/privacy":"Which voice inputs are private","room/presence":"Whether someone is nearby","humans/faces/tracked":"Faces the robot can follow","health/state":"How the robot is running","world/state":"What the robot knows about its surroundings",diagnostics:"Status reports from robot programs","schedule/next":"The next scheduled task","ears/classes":"Kinds of sound detected in the room","lamp/did":"The last thing the robot did","tasks/status":"Progress of current tasks"}},hp={lamp:GT};function HT(i){return Object.hasOwn(hp,i)?hp[i]:{fields:{},parts:[],calls:{},readers:{},topics:{},watch:{}}}const ul=i=>i.split("/")[0]||"Other";function VT(i){return!i||typeof i!="object"||!("tools"in i)||!Array.isArray(i.tools)?[]:i.tools.flatMap(e=>typeof e?.name=="string"?[e.name]:[])}function dp(i,e){const t=new Map;function n(a,r,o){t.has(a)||t.set(a,{topics:[],services:[],actions:[]}),t.get(a)[r].push(o)}for(const a of new Set(i.topics))n(ul(a),"topics",a);for(const a of i.services)n(ul(a),"services",a);for(const a of i.actions)n(a.split(/[_/]/)[0],"actions",a);const s=e.parts.filter(a=>a.programs.some(r=>t.has(r)));return{programs:t,parts:s}}function WT(i,e){const t=n=>e.flatMap(s=>i.get(s)?.[n]??[]);return{topics:t("topics"),services:t("services"),actions:t("actions")}}function qT(i,e,t,n){const s=i.try,a=n.calls[s];if(a&&e.services.includes(s))return{...a,name:s};if(a&&e.actions.includes(s)&&t.includes("actions/call"))return{name:"actions/call",label:a.label,request:{name:s,args:a.request}};const r=e.topics.includes(s)?s:e.topics[0];return r?{name:r,label:"Read "+r}:void 0}function up(i,e,t,n){return e!=="simulated lamp-bridge"||!t.includes("sim/sense")?[]:Object.entries(i.simulation??{}).map(([s,a])=>({label:s,name:"sim/sense",request:a,off:n,part:i.title}))}function XT({name:i,request:e}){const t=JSON.stringify(i),n=JSON.stringify(e),s=o=>"'"+o.replaceAll("'","'\\''")+"'",a=e?`print(pai.call(${t}, ${n}))`:`with pai.listen(${t}, seconds=10) as stream:
        for message in stream:
            print(message)
            break`,r=e?`console.log(await robot.call(${t}, ${n}));`:`for await (const message of robot.listen(${t}, { seconds: 10 })) {
    console.log(message);
    break;
  }`;return{CLI:e?`pai call ${s(i)} ${s(n)}`:`pai echo --once --timeout 10 -- ${s(i)}`,Python:`import pai

with pai.connect():
    ${a}`,JavaScript:`import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
try {
  ${r}
} finally {
  robot.close();
}`}}function jT(i,e){if(!e||typeof e!="object")return"";const t=e;return Object.entries(i).flatMap(([n,s])=>{const a=t[n];if(typeof a!="string"&&typeof a!="number"&&typeof a!="boolean")return[];const r=String(a);return typeof s=="string"?s.replace("{value}",()=>r):Object.hasOwn(s,r)?s[r]:[]}).join(" · ")}function KT(i,e){let t,n=[],s,a=0;const r=document.createElement("div");i.after(r);const o=[],l=new Map;let c;const h=new Kn({color:16760165,side:fn});h.onBeforeCompile=v=>{v.vertexShader=v.vertexShader.replace("#include <begin_vertex>",`#include <begin_vertex>
  transformed += normalize(normal) * 0.004;`)},h.customProgramCacheKey=()=>"learn-outline";function d(v,S){const T=v.material;if(!(T instanceof un))return;const _=T.clone();_.emissive.setHex(16750916),_.emissiveIntensity=S,v.material=_,o.push(()=>{v.material===_&&(v.material=T),_.dispose()})}function u(v){const S=v instanceof Es?new Es(v.geometry,h):new it(v.geometry,h);S instanceof Es&&v instanceof Es&&S.bind(v.skeleton,v.bindMatrix),S.raycast=()=>{},S.castShadow=S.receiveShadow=!1,v.add(S),o.push(()=>S.removeFromParent())}function f(){for(const v of o.splice(0))v();for(const[v,S]of l)S===s?(d(v,.65),u(v)):S===c&&d(v,.3)}function g(v,S){n=v,s=S;for(const A of o.splice(0))A();if(l.clear(),c&&!v.includes(c)&&(c=void 0),r.replaceChildren(),cancelAnimationFrame(a),!t||!n.length)return;const{model:T,camera:_}=t,M=[];for(const A of n){const R=T.getObjectByName(A.node);if(R)if(A.offset){const[L,F]=A.offset,C=document.createElement("button");C.className="learn-pin",C.title=A.title,C.setAttribute("aria-label",A.title),C.setAttribute("aria-pressed",String(S===A)),C.onclick=()=>e(A),r.append(C);const k=R.children.length&&!("isBone"in R)?R.worldToLocal(new kn().setFromObject(R).getCenter(new N)):new N,z=new N;M.push(()=>{z.copy(k).applyMatrix4(R.matrixWorld).project(_),C.hidden=Math.abs(z.z)>1,C.style.transform=`translate(${(z.x+1)*innerWidth/2+L}px,${(1-z.y)*innerHeight/2+F}px)`})}else R.traverse(L=>{!(L instanceof it)||l.has(L)||A.materials&&!A.materials.includes(L.material.name)||l.set(L,A)})}f();function D(){for(const A of M)A();a=requestAnimationFrame(D)}M.length&&D()}i.addEventListener("mirror:model",v=>{t=v.detail,g(n,s)});let b;i.addEventListener("mirror:lamp-pick",v=>{b=void 0;const S=l.get(v.detail.hit.object);S&&e(S)}),i.addEventListener("pointerdown",v=>{b=v.isPrimary&&v.button===0?v:void 0}),i.addEventListener("pointercancel",()=>{b=void 0});const m=new Pd;function p(v,S){if(!t||!l.size)return;const T=i.getBoundingClientRect();m.setFromCamera(new Ee(2*(v-T.left)/T.width-1,1-2*(S-T.top)/T.height),t.camera);for(const M of l.keys())M instanceof Es&&M.computeBoundingSphere();const _=m.intersectObjects([...l.keys()],!1)[0];return _&&l.get(_.object)}function x(v){i.style.cursor=v?"pointer":"",v!==c&&(c=v,f())}let y;return i.addEventListener("pointermove",v=>{if(v.pointerType==="touch"||v.buttons)return x(void 0);y||requestAnimationFrame(()=>{const S=y;y=void 0,x(p(S.clientX,S.clientY))}),y=v}),i.addEventListener("pointerleave",()=>x(void 0)),i.addEventListener("click",v=>{if(!b||Math.hypot(v.clientX-b.clientX,v.clientY-b.clientY)>5)return;const S=p(v.clientX,v.clientY);S&&e(S)}),g}function ut(i,e="",t=""){const n=document.createElement(i);return n.textContent=e,n.className=t,n}function Dn(i,e){const t=ut("button",i);return t.onclick=e,t}function fp(i){const e=ut("div");for(const[t,n]of Object.entries(i))e.append(ut("h4",t),ut("div",n.join(" · ")||"None advertised"));return e}function pp(i,e,t,n,s=!0){const a=ut("output"),r=ut("pre"),o=ut("div","","learn-row"),l=ut("div","","learn-row");let c=t[0],h="CLI",d=()=>{};function u(){r.textContent=XT(c)[h];for(const p of o.children)p.setAttribute("aria-pressed",String(p.textContent===h));for(const[p,x]of[...l.children].entries())x.setAttribute("aria-pressed",String(t[p]===c))}function f(p){for(const[x,y]of[...l.querySelectorAll("button")].entries())y.disabled=p||!!t[x].off,y.title=t[x].off?"Turn on the "+t[x].off+" above to try this.":""}function g(p){a.textContent=p instanceof Error?p.message:s?(JSON.stringify(p)??"Done").slice(0,180):"✓ "+c.label+(c.part?" · see "+c.part:""),f(!1)}async function b(p){if(c=p,u(),f(!0),a.textContent=p.request?"Calling…":"Waiting for one message…",p.request)try{g(await e.call(p.name,p.request))}catch(x){g(x)}else{const x=e.subscribe(p.name,v=>{d(),g(v)}),y=setTimeout(()=>{x(),g(new Error("No message in 10 seconds"))},1e4);d=()=>{x(),clearTimeout(y)}}}for(const p of t)l.append(Dn((s?"Try · ":"")+p.label,()=>b(p)));if(f(!!n),n&&(a.textContent="Turn on the "+n+" above to try this."),!s)return i.append(l,a),()=>d();for(const p of["CLI","Python","JavaScript"])o.append(Dn(p,()=>{h=p,u()}));u();const m=Dn("Copy",async()=>{try{await navigator.clipboard.writeText(r.textContent??""),m.textContent="Copied"}catch{window.getSelection()?.selectAllChildren(r),m.textContent="Select & copy"}setTimeout(()=>{m.textContent="Copy"},1800)});return i.append(l,a,o,r,m),()=>d()}const ra=[["This is your robot","This is {name}, live. It moves and lights up as the real one does. Drag to look around."],["It senses","It sees, hears and feels. Click a part of it to see what that part senses."],["It runs programs","Small programs each do one job, like seeing or moving. How it works shows them at work."],["Topics and services","A topic is a stream of messages anyone can read. A service is a question with an answer."],["Now try it","Press Try on any part to make it act, then copy the same line into your own program."]];function $T(i,e){const t="mirror.tour.1",n=ut("aside");n.id="learn-tour",n.setAttribute("aria-label","Robot tour"),n.setAttribute("aria-live","polite"),document.body.append(n);let s=0;const a=()=>{n.hidden=!0};function r(o){s=o,n.hidden=!1;const[l,c]=ra[o],h=(b,m,p)=>{const x=Dn(m,()=>r(p));return x.className="tour-arrow",x.setAttribute("aria-label",b),x.disabled=p<0||p>=ra.length,x},d=ut("div","","tour-dots");ra.forEach(([b],m)=>{const p=Dn("",()=>r(m));p.setAttribute("aria-label",`Step ${m+1} of ${ra.length}: ${b}`),m===o&&p.setAttribute("aria-current","step"),d.append(p)});const u=Dn("Skip",a);u.className="tour-skip";const f=ut("div","","tour-row");f.append(h("Back","‹",o-1),d,o===ra.length-1?Dn("Start exploring",()=>{a(),i()}):h("Next","›",o+1));const g=ut("div","","tour-head");g.append(ut("h4",l),u),n.replaceChildren(g,ut("p",c.replace("{name}",e())),f)}n.addEventListener("keydown",o=>{o.key==="Escape"&&a(),o.key==="ArrowRight"&&s<ra.length-1&&r(s+1),o.key==="ArrowLeft"&&s>0&&r(s-1)}),window.addEventListener("mirror:tour",()=>r(0)),n.hidden=!0;try{if(localStorage.getItem(t))return;localStorage.setItem(t,"seen")}catch{}r(0)}function YT(i,e){const t=HT(e),n=document.getElementById("learn-body"),s=n.closest("details"),a=document.getElementById("panels"),r=document.getElementById("topics");let o,l=[],c=[],h=new Set,d=dp({topics:[],services:c,actions:[]},t),u,f=!1,g="";const b=[],m=new Map,p=KT(document.querySelector("#stage"),A=>x(!1,A));function x(A,R){A||(g=""),f=A,u=R,y(),n.scrollTop=0,s.scrollIntoView({block:"nearest"})}function y(){for(const F of b.splice(0))F();m.clear();const A=!a.hidden&&!s.hidden&&s.open,R=typeof u=="object"&&d.parts.includes(u)?u:void 0;if(p(A&&!f?d.parts:[],R),!A)return;const L=ut("div","","learn-row learn-nav");if(L.append(Dn("Parts",()=>x(!1)),Dn("How it works",()=>x(!0)),Dn("Tour",()=>window.dispatchEvent(new Event("mirror:tour")))),L.children[Number(f)].setAttribute("aria-pressed","true"),n.replaceChildren(L),!d.programs.size){n.append(ut("p","Waiting for robot declarations…"));return}if(R){const F=WT(d.programs,R.programs);n.append(ut("h3",R.title),ut("p",R.about));const C=qT(R,F,c,t),k=up(R,i.info?.name,c),z=R.device&&!Xt[R.device]?R.device:void 0;for(const J of R.readings??[]){if(!h.has(J)||!t.fields[J]||(F.topics.includes(J)||F.topics.push(J),z))continue;const G=ut("div","","learn-reading");G.title=J,G.hidden=!0,n.append(G),b.push(i.subscribe(J,j=>{const ee=jT(t.fields[J],j);ee&&ee!==G.textContent&&(G.textContent=ee,G.hidden=!1)}))}k.length&&n.append(ut("h4","Simulator"));const H=[...k,...C?[C]:[]];H.length&&b.push(pp(n,i,H,z)),k.length&&F.services.push("sim/sense"),n.append(fp(F))}else if(f)if(typeof u=="string"&&d.programs.has(u))n.append(Dn("← All programs",()=>{g="",x(!0)}),ut("h3",u),fp(d.programs.get(u)));else{n.append(ut("p","Lines flash on messages Mirror receives. Select a program for details."));const F=ut("input");F.type="search",F.placeholder="Find a program or topic",F.setAttribute("aria-label","Search programs, topics, services and actions"),F.value=g;const C=ut("p","No matching programs."),k=new Map,z=()=>{g=F.value;const J=g.trim().toLowerCase();C.hidden=!1;for(const[G,j]of k)G.hidden=!j.includes(J),G.hidden||(C.hidden=!0)};n.append(F,C);const H=J=>Dn(J,()=>x(!0,J));for(const[J,G]of d.programs){const j=ut("section","","learn-group"),ee=H(J);j.append(ee);for(const he of G.topics){const re=ut("div","","learn-edge"),V=t.readers[he],se=ut("span",he);re.append(se,V&&d.programs.has(V)?H(V):ut("small","Mirror")),m.set(he,se),j.append(re)}for(const he of[...G.services,...G.actions])j.append(ut("small","↳ "+he+"()"));k.set(j,[J,...G.topics,...G.services,...G.actions].join(" ").toLowerCase()),n.append(j)}F.oninput=z,z(),b.push(...Object.entries(t.watch).filter(([J,G])=>m.has(J)&&(!G||Xt[G])).map(([J])=>i.subscribe(J,()=>{})))}else{n.append(ut("p",d.parts.length?"Click a part on the robot or choose one here.":"See How it works for available programs."));const F=ut("div","","learn-row");for(const k of d.parts)F.append(Dn(k.title,()=>x(!1,k)));n.append(F);const C=d.parts.flatMap(k=>up(k,i.info?.name,c,k.device&&!Xt[k.device]?k.device:void 0));C.length&&(n.append(ut("h4","Try in the simulator")),b.push(pp(n,i,C,void 0,!1)))}}const v=i.onMessage;i.onMessage=(A,R)=>{v(A,R);const L=m.get(A);if(!L||L.closest("[hidden]")||L.getAnimations().length||matchMedia("(prefers-reduced-motion: reduce)").matches)return;const F=[{color:"#ffbd65",borderColor:"#ffbd65"},{}];L.animate(F,350),L.closest("section").firstElementChild.animate(F,350)};function S(){c=[...i.services.values()].map(R=>R.name);const A=[...i.channels.values()].map(R=>R.topic).sort();h=new Set(A),d=dp({topics:A,services:c,actions:l},t),y()}const T=i.onChannels;i.onChannels=()=>{T();for(const A of r.querySelectorAll(".topic")){const R=A.dataset.topic;if(A.querySelector(".learn-description"))continue;const L=R.split("/").slice(1).join(" ").replaceAll("_"," "),F=t.topics[R]??[ul(R),L].join(" · ");A.querySelector(".topic-head").append(ut("small",F,"learn-description"))}_(),S()};function _(){let A="";for(const R of r.querySelectorAll(".topic")){const L=ul(R.dataset.topic);!R.hidden&&L!==A?R.dataset.program=L:delete R.dataset.program,R.hidden||(A=L)}}document.getElementById("filter").addEventListener("input",_);const M=i.onServices;i.onServices=()=>{M();const A=[...i.services.values()].find(R=>R.name==="actions/tools");o!==A&&(o=A,l=[],A&&i.call(A.name,{}).then(R=>{A===o&&(l=VT(R),S())}).catch(()=>{})),S()};const D=new MutationObserver(y);for(const A of[s,a])D.observe(A,{attributeFilter:["hidden","open"]});return $T(()=>{Fd("learn"),x(!1)},()=>document.getElementById("lamp-name")?.textContent?.trim()||"your robot"),y(),A=>{(f||!u||typeof u=="object"&&u.device===A)&&y()}}const mp=.15,JT=.6,ZT=400;class l0{blocks=0;lost=0;cancelled=0;header=null;level=0;heardAt=0;context=null;gain=null;next=0;queued=[];volume=.8;makeContext;constructor(e){this.makeContext=e??(()=>new AudioContext({latencyHint:"interactive"}))}get playing(){return this.context!==null}get pending(){return this.queued.length}async start(){if(this.context)return!0;const e=this.makeContext(),t=e.createGain();t.gain.value=this.volume,t.connect(e.destination),this.context=e,this.gain=t,this.forget();try{gp(e)&&await e.resume()}catch(n){throw this.context===e&&this.stop(),n}return this.context===e}stop(){const e=this.context;this.context=null,this.gain=null,this.cancel(),this.forget(),e&&gp(e)&&e.close().catch(()=>{})}restart(){this.cancel(),this.forget()}setVolume(e){this.volume=Math.min(1,Math.max(0,e)),this.gain&&(this.gain.gain.value=this.volume)}levelAt(e=performance.now()){return this.heardAt&&e-this.heardAt<ZT?this.level:0}quietFor(e=performance.now()){return this.heardAt?(e-this.heardAt)/1e3:1/0}push(e,t=performance.now()){const n=e,s=n?.audio;if(!s||typeof n.pcm_b64!="string")return;const a=Number(s.sample_rate),r=Number(s.channels)||1;if(!(a>=3e3&&a<=384e3)||r<1||r>8||s.sample_format&&s.sample_format!=="S16LE")return;const o=Number(s.sequence)||0,l=this.header;if(l&&(l.sample_rate!==a||l.channels!==r))this.restart();else if(l){const x=o-l.sequence;x>1&&(this.lost+=x-1)}this.header={sample_rate:a,channels:r,sample_format:"S16LE",sequence:o};const c=QT(n.pcm_b64),h=Math.floor(c.length/2/r);if(h===0)return;const d=new DataView(c.buffer,c.byteOffset,c.byteLength),u=this.context,f=u?u.createBuffer(r,h,a):null;let g=0;for(let x=0;x<r;x+=1){const y=f?.getChannelData(x);for(let v=0;v<h;v+=1){const S=d.getInt16((v*r+x)*2,!0)/32768;g+=S*S,y&&(y[v]=S)}}if(this.level=Math.sqrt(g/(h*r)),this.heardAt=t,this.blocks+=1,!u||!f||!this.gain)return;const b=u.currentTime,m=h/a;for(;this.queued.length&&this.queued[0].end<=b;)this.queued.shift();this.next<b+.01?this.next=b+mp:this.next+m>b+JT&&(this.cancelled+=this.queued.length,this.cancel(),this.next=b+mp);const p=u.createBufferSource();p.buffer=f,p.connect(this.gain),p.start(this.next),this.queued.push({source:p,end:this.next+m}),this.next+=m}cancel(){for(const{source:e}of this.queued){try{e.stop()}catch{}e.disconnect()}this.queued=[],this.next=0}forget(){this.header=null,this.level=0,this.heardAt=0,this.blocks=0,this.lost=0,this.cancelled=0}}function gp(i){return typeof OfflineAudioContext<"u"&&i instanceof OfflineAudioContext?!1:typeof i.close=="function"}function QT(i){const e=atob(i),t=new Uint8Array(e.length);for(let n=0;n<e.length;n+=1)t[n]=e.charCodeAt(n);return t}class eE{phase="off";topic="";note="";player;read;changed;attempt=0;stopReading=null;constructor(e,t,n=()=>{}){this.player=e,this.read=t,this.changed=n}toggle(){return this.phase==="off"?this.start():(this.stop(),Promise.resolve())}async start(){if(this.phase!=="off")return;const e=++this.attempt;this.phase="starting",this.note="",this.changed();let t=!1,n="";try{t=await this.player.start()}catch(s){n=s instanceof Error?s.message:String(s)}if(e===this.attempt){if(!t){this.player.stop(),this.phase="off",this.note=n?`no sound: ${n}`:"",this.changed();return}this.phase="on",this.bind(),this.changed()}}stop(){this.attempt+=1,this.unbind(),this.player.stop(),this.phase="off",this.changed()}choose(e){e!==this.topic&&(this.topic=e,this.phase==="on"&&(this.unbind(),this.player.restart(),this.bind(),this.changed()))}lost(){this.player.restart(),this.changed()}bind(){this.topic&&!this.stopReading&&(this.stopReading=this.read(this.topic,e=>this.player.push(e)))}unbind(){this.stopReading?.(),this.stopReading=null}}const tE=i=>{try{return atob(i.slice(0,64)).includes("simulated camera")}catch{return!1}},Ac=60;class nE{least=new Map;note(e,t=Date.now()){if(e<=0n)return;const n=t-Number(e/1000000n),s=Math.floor(t/1e3),a=this.least.get(s);if((a===void 0||n<a)&&this.least.set(s,n),this.least.size>Ac+5)for(const r of this.least.keys())r<=s-Ac&&this.least.delete(r)}lampNowMs(e=Date.now()){const t=Math.floor(e/1e3);let n=null;for(const[s,a]of this.least)s>t-Ac&&(n===null||a<n)&&(n=a);return n===null?null:e-n}}function iE(i,e,t=Date.now()){const{sec:n,nsec:s}=i??{},a=s??0;if(typeof n!="number"||!Number.isFinite(n)||n<=0||typeof a!="number"||!Number.isFinite(a)||a<0||a>=1e9)return{seconds:null,why:"no capture time",basis:"none"};const r=n*1e3+a/1e6,o=e===null?"computer":"lamp",l=((e??t)-r)/1e3;if(l<-1){const c=o==="lamp"?"the lamp's clock":"this computer's clock (the lamp's is not known yet)";return{seconds:null,why:`capture time ${fl(-l)} ahead of ${c}`,basis:o}}return{seconds:Math.max(0,l),why:"",basis:o}}function fl(i){if(i<10)return`${i.toFixed(1)} s`;if(i<120)return`${Math.round(i)} s`;const e=Math.round(i/60);return e<60?`${e} min`:`${(i/3600).toFixed(i<36e3?1:0)} h`}const Vh=3e3,sE=["yellow","red","green","blue","cyan","purple","orange","pink","white","warm"];function bp(i){if(!i||typeof i!="object"||Array.isArray(i))return null;const{on:e,colour:t,level:n}=i;return typeof e!="boolean"||typeof t!="string"||!sE.includes(t)||typeof n!="number"||!Number.isInteger(n)||n<1||n>5?null:{on:e,colour:t,level:n}}class aE{state=null;drawn=null;fromState(e,t=0n,n=performance.now()){const s=bp(e);return s&&(this.state={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}fromDrawn(e,t=0n,n=performance.now()){const s=bp(e);return s&&(this.drawn={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}now(e=performance.now(),t=null){const n=s=>e-s.arrivedMs<=Vh&&(t===null||s.sentMs<=0||t-s.sentMs<=Vh);return this.drawn&&n(this.drawn)?{light:this.drawn.light,source:"light/drawn",stale:!1}:this.state?{light:this.state.light,source:"light/state",stale:!n(this.state)}:this.drawn?{light:this.drawn.light,source:"light/drawn",stale:!0}:null}}const rE=8765;function c0(i){const e=i.toLowerCase().replace(/^\[|\]$/g,"").replace(/\.$/,"");return e==="localhost"||e==="::1"||/^127(\.\d{1,3}){3}$/.test(e)||/^::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}$/.test(e)}function va(i){let e=i.trim().replace(/^(?:wss?|https?):\/\//i,"").replace(/\/.*$/,"").toLowerCase();if(!e||/[\s@?#]/.test(e))return null;!e.startsWith("[")&&(e.match(/:/g)??[]).length>1&&(e=`[${e}]`);const t=/^(\[[^\]]+\]|[^:[\]]+)(?::(\d{1,5}))?$/.exec(e);return!t||t[2]!==void 0&&!(Number(t[2])>=1&&Number(t[2])<=65535)?null:`${t[1]}:${t[2]??rE}`}function Ud(i){if(!i.protocol.startsWith("http")||!i.host||c0(i.hostname))return null;const e=/:\d+$/.test(i.host.replace(/^\[[^\]]*\]/,""));return va(e?i.host:`${i.host}:${i.protocol==="https:"?443:80}`)}const h0=(i,e="http:")=>`${e==="https:"?"https":"http"}://${i}/`;function oE(i,e,t){const n=va(t),s=Ud(i);return n?s?n===s&&va(e)===s?null:{navigate:h0(n,i.protocol)}:n===va(e)?null:{lamp:n}:null}function lE(i,e){const t=Ud(i),n=e?va(e):null;return!t||!n||n===t?null:`${n} takes only its own page and pages on this computer, not ${t}'s`}const ke=i=>{const e=document.querySelector(i);if(!e)throw new Error(`Mirror's page has no ${i}`);return e},Pn=(i,e="",t="")=>{const n=document.createElement(i);return e&&(n.className=e),t&&(n.textContent=t),n},d0=()=>new Date().toLocaleTimeString("en-GB",{hour12:!1}),Or=new URLSearchParams(window.location.search),cE=window.location.protocol.startsWith("http")&&window.location.host,xi=Or.get("lamp")?.trim()||(cE?window.location.host:"127.0.0.1:8765"),hE=/^wss?:\/\//i.test(xi)?xi:`${window.location.protocol==="https:"?"wss":"ws"}://${xi}/`,u0=lE(window.location,Or.get("lamp")),$e=new NT(hE,{refused:u0??void 0});ke("#lamp-name").textContent=Fn.name;const oi=ke("#panels"),Wh=ke("#inspect"),Od=ke("#gallery");ke("#room").onclick=()=>Od.showModal();const kr=ke("#address");kr.value=xi;kr.size=Math.max(12,xi.length);kr.title=Ud(window.location)?"Enter another robot's address to open its own Mirror":"Enter the robot's address (host:port) to connect";kr.addEventListener("keydown",i=>{if(i.key!=="Enter")return;const e=oE(window.location,xi,kr.value);if(!e)return;if("navigate"in e){window.location.href=e.navigate;return}const t=new URLSearchParams(window.location.search);t.set("lamp",e.lamp),window.location.search=t.toString()});const Rc=ke("#lamp-mirror"),Cc=va(xi);u0&&Cc&&(Rc.href=h0(Cc,window.location.protocol),Rc.textContent=`open ${Cc}'s own Mirror`,Rc.hidden=!1);document.title=`Mirror · ${Fn.name}`;const Do=ke("#link-state"),pl=ke("#server"),f0=ke("#counts"),p0=i=>{Do.dataset.phase=i.phase,Do.querySelector("b").textContent=i.phase==="open"?"":i.phase==="connecting"?"connecting…":i.phase==="refused"?"refused":"reconnecting…",Do.title=i.why?xi+" · "+i.why:xi,Do.querySelector("i").setAttribute("aria-label",i.phase==="open"?"Connected":i.phase),pl.textContent=i.phase==="refused"?i.why??"":$e.info?.name??"",pl.dataset.level=i.phase==="refused"?"2":""},Rs=ke("#sim-speech"),xa=window.speechSynthesis;let Br="";const dE=()=>{!Xt.speaker||!Br||!xa||!window.SpeechSynthesisUtterance||Ra.includes("sim/speech")||Ra.includes("sim/host_speaker")||(xa.cancel(),xa.speak(new SpeechSynthesisUtterance(Br)))},_r=ke("#media-note");let Ra="",kt=!1;const zr=ke("#live-room"),m0=ke("#home-room");document.body.dataset.place="home-office-morning";function Dl(i){if(i===kt||i&&zr.hidden)return;kt=i;const e=kt?"live":"home-office-morning";document.body.dataset.place=e;const t=kt?"This computer":"Home office · Morning";ke("#room span").textContent=t,ke("#devices .live-badge").hidden=!kt,ke("#room").setAttribute("aria-label","Change room · "+(kt?"LIVE · ":"")+t),zr.setAttribute("aria-current",String(kt)),m0.setAttribute("aria-current",String(!kt)),_r.hidden=!0,kt||Fc("simulated"),Wd(""),Gr=0,sn.stop(),Ct?.stage.setPlace(e),Ct?.stage.shot(kt||!Or.has("person")?"hero":"two"),C0(kt),Fa.restart(),window.dispatchEvent(new CustomEvent("mirror:place",{detail:{id:e}})),kt&&Fc("live"),Xh("camera"),Xh("mic"),zs()}zr.onclick=()=>{Od.close(),Dl(!0)};m0.onclick=()=>Dl(!1);window.addEventListener("pagehide",()=>Dl(!1));function kd(){Ra.includes("sim/host_speaker")&&$e.call("sim/host_speaker",{on:Xt.speaker}).catch(()=>{})}window.setInterval(()=>{Xt.speaker||kd()},2e3);function g0(){const e=c0(location.hostname)&&xi===location.host&&window.top===window&&!Rs.hidden?[...$e.services.values()].map(t=>t.name).filter(t=>["sim/sense","sim/host_speaker","sim/listen","sim/speech","sim/speaker"].includes(t)).sort().join(","):"";e!==Ra&&(Ra=e,zr.hidden=!e.split(",").includes("sim/sense"),kd(),kt&&zr.hidden&&Dl(!1),uE())}function uE(){au(),_r.hidden=!0,Ra&&(xa?.cancel(),au(zT($e,ke("#send-speech"),i=>{_r.textContent=i,_r.hidden=!i},b0,i=>{Gr=i},Wd)))}$e.onState=i=>{i.phase!=="open"&&b0.disconnected(),Rs.hidden=i.phase!=="open"||$e.info?.name!=="simulated lamp-bridge",g0();const e=i.phase==="open"&&Rs.hidden;document.body.classList.toggle("robot-link",e),kt||Fc(e?"robot":"simulated"),Ct&&(Ct.stage.simulated=!Rs.hidden),Rs.hidden&&Br&&(Br="",xa?.cancel()),p0(i),Fa.restart(),zs(),i.phase!=="open"&&(vl.textContent="voice",vl.dataset.state="",sn.lost())};const Bd=new nE;$e.onMessage=(i,e)=>{i!=="camera/jpeg"&&Bd.note(e)};$e.onStatus=(i,e)=>{pl.textContent=`${$e.info?.name??""}${e?` · ${e}`:""}`,pl.dataset.level=String(i)};p0($e.state);const fE=ke("#lamp-pane"),Ds=ke("#lamp-note"),pE=ke("#joints"),Fi=ke("#light-chip");let Ct=null,ml,gl="";const Pc=i=>{gl||=i,Ds.textContent=gl,Ds.dataset.error="true"};try{const i=ke("#stage"),e=yT(i,()=>Fd("customize"),t=>Ct&&Fn.matchRing(Ct,t));Ct=Fn.create(i,Pc,e),Or.has("person")&&(Ct.office.placePerson(Or.get("person")||"type").catch(t=>console.warn("Could not load the person",t)),Ct.stage.shot("two")),Ct.office.headBone=Fn.head,MT(ke("#stage"),$e,(t,n)=>Ct?.office.onHead(t,n,Fn.head)??!1),Ds.textContent="bringing in the model",ml=Ct.load(new URL(Fn.model,document.baseURI).href).then(()=>!0,t=>(Pc(`The robot could not be loaded: ${t instanceof Error?t.message:String(t)}`),!1))}catch(i){Pc(i instanceof Error?i.message:String(i)),ml=Promise.resolve(!1)}const mE=["pitch","roll","yaw","shoulder","elbow"],gE=mE.map(i=>{const e=Pn("dt","",i),t=Pn("dd","","–");return pE.append(e,t),t});$e.subscribe("body/joint_states",i=>Ct?.joints(i));$e.subscribe("body/limits",i=>Ct?.limits(i));const zd=new aE;let _p="";const Gd=()=>{const i=zd.now(performance.now(),Bd.lampNowMs()),e=JSON.stringify(i);if(e===_p)return;const t=Fi.querySelector("span"),n=Fi.querySelector("i");if(!i)Fi.dataset.source="",Fi.dataset.stale="false",Fi.title="",t.textContent="light not heard yet",n.style.background="transparent";else{const{light:s,source:a,stale:r}=i;Ct?.light(s),Fi.dataset.on=String(s.on),Fi.dataset.source=a,Fi.dataset.stale=String(r),Fi.title=`${a==="light/drawn"?"What the ring draws (light/drawn)":"The person's light (light/state): the ring has not said lately what it draws"}${r?`. Not said for over ${Vh/1e3} s: the lamp may show something else now.`:""}`,t.textContent=`${s.on?`${s.colour} · ${s.level}`:`off (${s.colour})`}${r?" · not current":""}`,n.style.background=s.on?bE[s.colour]??"#ffb547":"transparent"}_p=e};$e.subscribe("light/state",(i,e,t)=>{zd.fromState(i,t)&&Gd()});$e.subscribe("light/drawn",(i,e,t)=>{zd.fromDrawn(i,t)&&Gd()});window.setInterval(Gd,250);const bE={yellow:"#ffcc00",red:"#ff2a2a",green:"#1fff3a",blue:"#2f6bff",cyan:"#00e5ff",purple:"#a000ff",orange:"#ff6a00",pink:"#ff5a8a",white:"#fff0dc",warm:"#ff9a1f"};ml.then(i=>{i&&!gl&&(Ds.textContent="waiting for body/joint_states")});window.setInterval(()=>{if(!Ct)return;const i=Ct.said(),e=Ct.age();i.forEach((t,n)=>{gE[n].textContent=Number.isFinite(e)?`${t.toFixed(1)}°`:"–"}),!(gl||Ds.textContent==="bringing in the model")&&(Ds.textContent=Number.isFinite(e)?e<1?`live · ${qd("body/joint_states")}`:`no joint states for ${Math.round(e)} s`:"waiting for body/joint_states",Ds.dataset.stale=String(e>=1),fE.dataset.stale=String(e>=1))},200);const Wn=ke("#camera"),vp=ke("#camera-note"),bl=ke("#camera-empty"),_E=ke("#camera-simulated"),Dc=2;let Hd=0,os=0,Vd=null,ya="",_l=!1;function Wd(i){ya="",Wn.removeAttribute("src"),bl.textContent=i||"No picture yet",bl.hidden=!1,_l=!1,os=Hd=0,Vd=null}const b0=UT($e,i=>Wd(kt&&!i.startsWith("Webcam")?"Waiting for webcam":i)),vE=i=>{const e=i;if(typeof e?.data!="string"||!e.data||!Rs.hidden&&e.frame_id==="webcam"!==kt)return;ya=`data:image/${typeof e.format=="string"&&/^[a-z0-9]+$/i.test(e.format)?e.format.toLowerCase():"jpeg"};base64,${e.data}`,_l=tE(e.data),Hd+=1,os=performance.now(),Vd=e.timestamp};window.setInterval(()=>{ya&&(Wn.src=ya,ya="")},200);const _0=ke("#camera-frame");let As=null;const v0=i=>{_0.hidden=!i,i&&!As?As=$e.subscribe("camera/jpeg",vE):!i&&As&&(As(),As=null,ya="",Wn.removeAttribute("src"),bl.hidden=!1,os=0),x0()};Wn.addEventListener("load",()=>{Wn.hasAttribute("src")&&(bl.hidden=!0,Wn.dataset.frames=String(Hd))});const x0=()=>{const i=Wn.naturalWidth?` · ${Wn.naturalWidth}×${Wn.naturalHeight}`:"",e=os?(performance.now()-os)/1e3:1/0,t=os?iE(Vd,Bd.lampNowMs()):null,n=e>Dc||t?.seconds!==null&&t!==null&&t.seconds>Dc;Wn.classList.toggle("stale",!!os&&n),Wn.dataset.stale=String(!!os&&n);const s=t?t.seconds===null?` · ${t.why}`:` · captured ${fl(t.seconds)} ago${t.basis==="computer"?" (by this computer's clock)":""}`:"",a=e>Dc&&Number.isFinite(e)?` · last came ${fl(e)} ago`:"";_E.hidden=!(As&&_l),ke("#camera-toggle").title=Xt.camera?_l?"Showing a test card, no live webcam picture":"Show camera feed in Mirror":"Camera off in Mirror",vp.textContent=As?$e.channelOf("camera/jpeg")?`camera/jpeg · ${qd("camera/jpeg")}${i}${s}${a}`:`camera/jpeg · not advertised${s}${a}`:"camera/jpeg · closed: not read",_0.title=vp.textContent};window.setInterval(x0,250);v0(!1);const bn=new l0,On=ke("#audio-topic"),xE=ke("#audio-note"),yE=ke("#meter").querySelector("i"),y0=i=>/^(pai|lamp)_msgs\/Audio$/.test(i.schemaName)||/(^|\/)(audio|sleep_audio|play)$/.test(i.topic);let Ln="",Gr=0,Lc;const sn=new eE(bn,(i,e)=>$e.subscribe(i,e),()=>{On.setAttribute("aria-busy",String(sn.phase==="starting")),sn.phase==="off"&&(On.value=Ln="")});On.addEventListener("change",()=>{if(Ln=On.value,!Ln){sn.stop();return}sn.choose(Ln),sn.start()});window.setInterval(()=>{const i=performance.now(),e=sn.phase==="on"?bn.levelAt(i):Gr,t=e>0?Math.max(0,Math.min(1,(20*Math.log10(e)+60)/60)):0;yE.style.transform=`scaleX(${t.toFixed(3)})`;const n=bn.header,s=bn.quietFor(i),a=`${bn.lost?` · ${bn.lost} lost`:""}${bn.cancelled?` · ${bn.cancelled} skipped to catch up`:""}`,r=Ln&&!$e.channelOf(Ln)?$e.state.phase==="open"?`${Ln} is not advertised${sn.phase==="on"?": it plays when it is again":""}`:"waiting for the lamp":"";xE.textContent=sn.phase==="starting"?"starting the sound…":sn.phase==="off"?sn.note||r||(On.options.length?"":"no sound topic"):r||(n?`${(n.sample_rate/1e3).toFixed(n.sample_rate%1e3?1:0)} kHz · ${n.channels===1?"mono":`${n.channels} ch`}${a}${s>1?` · no sound for ${fl(s)}`:""}`:"waiting for sound")},100);function S0(){On.disabled=kt||!Xt.speaker||oi.hidden||vr("sound");for(const i of On.options)i.disabled=!!i.value&&!Xt.mic&&!i.value.endsWith("/play");(On.disabled||On.selectedOptions[0]?.disabled)&&sn.phase!=="off"&&sn.stop()}function SE(){const i=[...new Set([...$e.channels.values()].filter(y0).map(n=>n.topic))].sort(),e=Ln&&!i.includes(Ln)?[...i,Ln].sort():i,t=n=>i.includes(n)?n:`${n} (not advertised)`;(!On.options.length||e.map(t).join(`
`)!==[...On.options].slice(1).map(n=>n.text).join(`
`))&&On.replaceChildren(new Option("Off",""),...e.map(n=>new Option(t(n),n))),On.value=Ln,S0(),Ln&&sn.choose(Ln)}const oa=ke("#captions"),vl=ke("#voice-state"),Lo=[],xp=(i,e)=>{const t=e;if(typeof t?.text!="string")return;const n=typeof t.request=="number"?t.request:void 0,s=t.finished!==!1;i==="said"&&!Rs.hidden&&s&&(Br=t.text,dE());let a=[...Lo].reverse().find(o=>o.kind===i&&!o.finished&&o.request===n);const r=oa.scrollHeight-oa.scrollTop-oa.clientHeight<24;if(!a){const o=Pn("li",i);for(o.append(Pn("b","",i==="heard"?"Heard: ":"Said: "),Pn("span")),a={kind:i,request:n,finished:s,element:o},Lo.push(a),oa.append(o);Lo.length>80;)Lo.shift()?.element.remove()}a.finished=s,a.element.classList.toggle("partial",!s),a.element.querySelector("span").textContent=t.text,r&&(oa.scrollTop=oa.scrollHeight)},ME=()=>$e.subscribe("voice/state",i=>{const e=String(i?.state??"");vl.textContent=e?`voice: ${e}`:"voice",vl.dataset.state=e}),yp=ke("#topics"),wE=ke("#topics-note"),M0=ke("#filter"),TE=ke("#topic-names"),qn=new Map,EE=200,Sp=3e3;function qd(i){const e=qn.get(i);if(!e||!e.count)return"nothing yet";const t=performance.now();for(;e.times.length&&t-e.times[0]>Sp;)e.times.shift();if(e.times.length>=2){const s=Math.max(t-e.times[0],20),a=(e.times.length-1)*1e3/Math.min(Sp,s);return`${a>=10?a.toFixed(0):a.toFixed(1)} Hz`}const n=(t-e.last)/1e3;return n<60?`${n.toFixed(0)} s ago`:`${Math.round(n/60)} min ago`}function xl(i,e=0){if(typeof i=="string")return i.length>160?`${i.slice(0,48)}… (${i.length.toLocaleString("en")} characters)`:i;if(e>12||i===null||typeof i!="object")return i;if(Array.isArray(i)){const t=i.slice(0,64).map(n=>xl(n,e+1));return i.length>64?[...t,`… ${i.length-64} more`]:t}return Object.fromEntries(Object.entries(i).map(([t,n])=>[t,xl(n,e+1)]))}function AE(i){const e=Pn("div","topic");e.setAttribute("role","listitem"),e.dataset.topic=i.topic;const t=Pn("button","topic-head");t.type="button",t.setAttribute("aria-expanded","false");const n=Pn("span","names"),s=Pn("small","type",i.schemaName);n.append(Pn("span","name",i.topic),s);const a=Pn("span","rate","–"),r=Pn("span","preview");t.append(n,a,r);const o=Pn("pre","json");o.hidden=!0,e.append(t,o);const l={topic:i.topic,channel:i,heavy:y0(i),open:!1,gone:!1,latest:void 0,bytes:0,count:0,times:[],last:0,changed:!1,element:e,rate:a,preview:r,body:o,head:t,type:s,stop:null,refused:!1};return r.textContent=qh(l),$e.overhear(l.topic,(c,h)=>{l.latest=c,l.bytes=h,l.count+=1,l.last=performance.now(),l.times.push(l.last),l.times.length>400&&l.times.splice(0,l.times.length-400),l.changed=!0}),t.addEventListener("click",()=>{l.open=!l.open,t.setAttribute("aria-expanded",String(l.open)),o.hidden=!l.open,l.changed=!0,w0(l,l.open),T0(l)}),l}const qh=i=>i.heavy?"sound blocks · open to read":"open to read";function w0(i,e){e&&!i.stop?i.stop=$e.subscribe(i.topic,()=>{}):!e&&i.stop&&(i.stop(),i.stop=null)}const vr=i=>{const e=ke("#fold-"+i);return e.hidden||!e.open},Mp=matchMedia("(max-width: 759px)");function Xd(){const i=!oi.hidden&&!Mp.matches,e=Math.ceil(ke("#bar").getBoundingClientRect().bottom)+12;document.body.style.setProperty("--top",e+"px"),Ct?.stage.setRoom({left:i?ke("#side").offsetWidth+18:0,right:i?ke("#messages").offsetWidth+18:0,top:e,bottom:!oi.hidden&&Mp.matches?oi.offsetHeight:0})}let Ic,Nc=[];function zs(){const i=!oi.hidden;v0(Xt.camera&&(Fa.active()||i&&!vr("camera")));const e=i&&!vr("sound");if(S0(),e&&Xt.mic&&!kt?Lc??=$e.subscribe("ears/level",t=>{const n=t?.level_db;typeof n=="number"&&(Gr=10**(n/20))}):(Lc?.(),Lc=void 0,(!kt||!Xt.mic)&&(Gr=0)),e?Ic??=ME():(Ic?.(),Ic=void 0),e)Nc.length||(Nc=[$e.subscribe("voice/heard",t=>xp("heard",t)),$e.subscribe("voice/said",t=>xp("said",t))]);else for(const t of Nc.splice(0))t();for(const t of qn.values())t.open&&w0(t,i&&!vr("topics"));Xd()}function jo(i){oi.hidden=!i,Wh.setAttribute("aria-expanded",String(i)),Wh.querySelector("span").textContent=i?"Hide all panes":"Show all panes",zs(),ke("#panel-menu").hidePopover(),ke("#menu").focus({preventScroll:!0})}const Fa=t1($e,Xt,Wn,zs);Ct&&(Ct.office.afterDraw=Fa.frame);U0(i=>{Fa.restart(),Xh(i),i==="speaker"&&kd(),i==="speaker"&&!Xt.speaker&&xa?.cancel(),i==="mic"&&!Xt.mic&&(_r.hidden=!0),zs()});ST(zs);Wh.onclick=()=>jo(oi.hidden);window.addEventListener("resize",Xd);new ResizeObserver(Xd).observe(ke("#bar"));const Ca=ke("#fullscreen");Ca.disabled=!document.fullscreenEnabled;Ca.onclick=async()=>{try{document.fullscreenElement?await document.exitFullscreen():await document.documentElement.requestFullscreen()}catch{Ca.title="Full screen is unavailable in this window"}};document.addEventListener("fullscreenchange",()=>{Ca.setAttribute("aria-pressed",String(!!document.fullscreenElement)),Ca.title=document.fullscreenElement?"Exit full screen (F)":"Full screen (F)"});document.addEventListener("keydown",i=>{if(!Od.open){if(i.key==="Escape"&&document.fullscreenElement){document.exitFullscreen();return}if(!(i.key==="Escape"&&ke("#panel-menu").matches(":popover-open"))){if(i.key==="Escape"&&document.body.classList.contains("clean")){document.body.classList.remove("clean"),jo(!0);return}if(i.key==="Escape"&&!oi.hidden){jo(!1);return}i.ctrlKey||i.metaKey||i.altKey||i.repeat||i.target?.closest?.("input,select,textarea,[contenteditable]")||(i.key.toLowerCase()==="f"&&Ca.click(),i.key.toLowerCase()==="t"&&(document.body.classList.toggle("clean",!oi.hidden),jo(oi.hidden)))}}});zs();function T0(i){const e=$e.reading(i.topic),t=e?$e.refusalOf(i.topic):null;if(i.element.classList.toggle("refused",t!==null),t){i.refused=!0,i.rate.textContent="refused",i.preview.textContent=`refused by the bridge: ${t.why} · ${t.retryInMs?`asked again in ${Math.ceil(t.retryInMs/1e3)} s`:"asked again"}`;return}if(i.refused&&(i.refused=!1,i.changed=!0,i.count===0&&(i.preview.textContent=e?"":qh(i))),i.element.classList.toggle("unread",!e),!e){i.rate.textContent="–",i.preview.textContent=qh(i),i.count=0,i.times=[],i.latest=void 0;return}if(i.rate.textContent=i.count?qd(i.topic):"nothing yet",!i.changed||(i.changed=!1,i.count===0))return;const n=xl(i.latest),s=typeof n=="string"?n:JSON.stringify(n);i.preview.textContent=s.length>400?`${s.slice(0,400)}…`:s,i.open&&(i.body.textContent=`${typeof n=="string"?n:JSON.stringify(n,null,2)}

${i.bytes.toLocaleString("en")} bytes · ${d0()}`)}function E0(){const i=M0.value.trim().toLowerCase();let e=0;for(const n of qn.values()){const s=i!==""&&!n.topic.toLowerCase().includes(i)&&!n.channel.schemaName.toLowerCase().includes(i);n.element.hidden=s,s||(e+=1)}const t=[...qn.values()].filter(n=>!n.gone).length;wE.textContent=i?`${e} of ${qn.size}`:`${t}${t!==qn.size?` (and ${qn.size-t} gone)`:""}`}function RE(){Fa.channels();const i=new Map;for(const t of $e.channels.values())i.has(t.topic)||i.set(t.topic,t);for(const[t,n]of i){let s=qn.get(t);s||(s=AE(n),qn.set(t,s)),s.channel=n,s.type.textContent=n.schemaName}for(const t of qn.values())t.gone=!i.has(t.topic),t.element.classList.toggle("gone",t.gone);const e=[...qn.values()].sort((t,n)=>t.topic.localeCompare(n.topic));e.some((t,n)=>yp.children[n]!==t.element)&&yp.replaceChildren(...e.map(t=>t.element)),TE.replaceChildren(...e.map(t=>new Option(t.topic))),E0(),SE(),f0.textContent=`${i.size} topics · ${$e.services.size} services`}$e.onChannels=RE;M0.addEventListener("input",E0);window.setInterval(()=>{if(!oi.hidden&&!vr("topics"))for(const i of qn.values())i.element.hidden||T0(i)},EE);const CE=ke("#publish-topic"),PE=ke("#publish-body"),ki=ke("#publish-note");let A0="";$e.onRefused=(i,e)=>{i===A0&&(ki.dataset.bad="true",ki.textContent=`refused by the bridge: ${e}`)};ke("#publish").addEventListener("submit",i=>{i.preventDefault();const e=CE.value.trim();if(ki.dataset.bad="true",!e){ki.textContent="a topic first";return}let t;try{t=JSON.parse(PE.value)}catch(n){ki.textContent=`not JSON: ${n instanceof Error?n.message:String(n)}`;return}try{$e.publish(e,t),A0=e,ki.dataset.bad="false",ki.textContent=`sent on ${e} at ${d0()}`,ki.title="The bridge acknowledges nothing it takes: a refusal from it shows here."}catch(n){ki.textContent=n instanceof Error?n.message:String(n)}});const Ls=ke("#call-service"),Ll=ke("#call-body"),ns=ke("#call-note"),Io=ke("#call-reply"),DE={"voice/say":{text:"Hello from Mirror"},"body/mood":{gesture:"nod"},"body/gaze":{},"actions/call":{op:"call",name:"",args:{}},"skills/call":{op:"call",name:"",args:{}},"think/fast":{prompt:"A warm one-line hello"},"think/slow":{task:"Check tomorrow's weather"},"lamp/socket":{path:"/run/…sock",line:{}}};let jd=!1;Ll.addEventListener("input",()=>{jd=!0});const R0=i=>JSON.stringify(DE[i]??(/echo/.test(i)?{hello:"mirror"}:{}),null,1).replace(/\n\s*/g," ");let ii="";Ls.addEventListener("change",()=>{Ls.value&&(ii=Ls.value,jd||(Ll.value=R0(ii)),P0())});const C0=V0($e);function P0(){C0(kt);const i=[...new Set([...$e.services.values()].map(n=>n.name))].sort();!ii&&i.length&&(ii=i[0],jd||(Ll.value=R0(ii)));const e=ii!==""&&!i.includes(ii),t=[...e?[new Option(`${ii} (not advertised)`,"")]:[],...i.map(n=>new Option(n,n))];t.map(n=>n.text).join(`
`)!==[...Ls.options].map(n=>n.text).join(`
`)&&Ls.replaceChildren(...t),Ls.value=e?"":ii,f0.textContent=`${new Set([...$e.channels.values()].map(n=>n.topic)).size} topics · ${$e.services.size} services`}$e.onServices=()=>{P0(),g0()};const Xh=YT($e,Fn.id);ke("#call").addEventListener("submit",i=>{i.preventDefault();const e=Ls.value;if(ns.dataset.bad="true",!e){ns.textContent=ii?`${ii} is not advertised now: nothing was called`:"the lamp offers no services yet";return}let t;try{t=JSON.parse(Ll.value||"{}")}catch(s){ns.textContent=`not JSON: ${s instanceof Error?s.message:String(s)}`;return}const n=performance.now();ns.dataset.bad="false",ns.textContent=`calling ${e}…`,Io.classList.remove("bad"),$e.call(e,t).then(s=>{ns.textContent=`${e} replied in ${Math.round(performance.now()-n)} ms`,Io.textContent=typeof s=="string"?s:JSON.stringify(xl(s),null,2)},s=>{ns.dataset.bad="true",ns.textContent=`${e} failed after ${Math.round(performance.now()-n)} ms`,Io.classList.add("bad"),Io.textContent=s instanceof Error?s.message:String(s)})});window.mirror={ready:ml,drawn:()=>Ct?.drawn()??[],said:()=>Ct?.said()??[],soundBlocks:()=>bn.blocks,link:$e,listening:()=>({phase:sn.phase,topic:sn.topic,note:sn.note,lost:bn.lost,blocks:bn.blocks,cancelled:bn.cancelled,pending:bn.pending,sequence:bn.header?.sequence??null,level:bn.levelAt()}),Player:l0,ring:()=>Ct?.ringNow()??[]};export{Pr as $,Xn as A,nm as B,st as C,tm as D,Tr as E,Td as F,wn as G,jt as H,Os as I,rb as J,Zp as K,Bs as L,Ft as M,rs as N,eh as O,sh as P,Eh as Q,ih as R,Lt as S,Xm as T,Mn as U,x2 as V,it as W,N as X,St as Y,hs as Z,Zn as _,IE as a,LE as b,Mm as c,Nt as d,si as e,En as f,nh as g,wh as h,nl as i,Ch as j,Ah as k,Rh as l,Wo as m,Go as n,Ho as o,ph as p,hh as q,ch as r,tl as s,lh as t,oh as u,ah as v,rh as w,sm as x,cd as y,Us as z};
