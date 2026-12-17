import{P as _,U as M,R as C,F as T,C as v,S as N,L as P,a as A,b as E,A as S,c as b,N as F,d as w,e as R,W as f,H as I,f as y,g as O,h as x}from"./mirror.js?v=239bb7e5926e";import{i as q}from"./mirror.js?v=239bb7e5926e";const h={name:"OutputShader",uniforms:{tDiffuse:{value:null},toneMappingExposure:{value:1}},vertexShader:`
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

		#include <tonemapping_pars_fragment>
		#include <colorspace_pars_fragment>

		varying vec2 vUv;

		void main() {

			gl_FragColor = texture2D( tDiffuse, vUv );

			// tone mapping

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

			// color space

			#ifdef SRGB_TRANSFER

				gl_FragColor = sRGBTransferOETF( gl_FragColor );

			#endif

		}`};class G extends _{constructor(){super(),this.isOutputPass=!0,this.uniforms=M.clone(h.uniforms),this.material=new C({name:h.name,uniforms:this.uniforms,vertexShader:h.vertexShader,fragmentShader:h.fragmentShader}),this._fsQuad=new T(this.material),this._outputColorSpace=null,this._toneMapping=null}render(t,e,s){this.uniforms.tDiffuse.value=s.texture,this.uniforms.toneMappingExposure.value=t.toneMappingExposure,(this._outputColorSpace!==t.outputColorSpace||this._toneMapping!==t.toneMapping)&&(this._outputColorSpace=t.outputColorSpace,this._toneMapping=t.toneMapping,this.material.defines={},v.getTransfer(this._outputColorSpace)===N&&(this.material.defines.SRGB_TRANSFER=""),this._toneMapping===P?this.material.defines.LINEAR_TONE_MAPPING="":this._toneMapping===A?this.material.defines.REINHARD_TONE_MAPPING="":this._toneMapping===E?this.material.defines.CINEON_TONE_MAPPING="":this._toneMapping===S?this.material.defines.ACES_FILMIC_TONE_MAPPING="":this._toneMapping===b?this.material.defines.AGX_TONE_MAPPING="":this._toneMapping===F?this.material.defines.NEUTRAL_TONE_MAPPING="":this._toneMapping===w&&(this.material.defines.CUSTOM_TONE_MAPPING=""),this.material.needsUpdate=!0),this.renderToScreen===!0?(t.setRenderTarget(null),this._fsQuad.render(t)):(t.setRenderTarget(e),this.clear&&t.clear(t.autoClearColor,t.autoClearDepth,t.autoClearStencil),this._fsQuad.render(t))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const o={width:320,height:240,everyMs:500,fov:66,quality:.72};function U(r,t=Date.now()){return{timestamp:{sec:Math.floor(t/1e3),nsec:t%1e3*1e6},frame_id:"head",data:r,format:"jpeg"}}function D(r,t,e){const s=new Uint8ClampedArray(new ArrayBuffer(r.length)),a=t*4;for(let i=0;i<e;i++)s.set(r.subarray(i*a,(i+1)*a),(e-1-i)*a);return s}const L=r=>{let t="";for(let e=0;e<r.length;e+=32768)t+=String.fromCharCode(...r.subarray(e,e+32768));return btoa(t)};class H{camera=new R(o.fov,o.width/o.height,.02,12);running=!1;busy=!1;last=0;hdr;ldr;output;pixels=new Uint8Array(o.width*o.height*4);canvas;frames=0;quiet;element;send;constructor(t){this.send=t,this.camera.rotation.set(Math.PI/2,0,Math.PI),this.camera.position.set(0,.012,0)}get active(){return this.running}attach(t){t&&this.camera.parent!==t&&t.add(this.camera)}run=0;start(){this.running=!0,this.last=0,this.run++}stop(){this.running=!1,this.run++}render(t,e,s=performance.now()){if(this.element=t.domElement,t.domElement.dataset.headCamera=this.running?this.camera.parent?"on":"waiting":"off",!this.running||this.busy||!this.camera.parent||s-this.last<o.everyMs||this.quiet?.())return;const a=t.domElement;if(a.dataset.loading)return;const i=a.dataset.place;this.last=s,this.busy=!0;const{width:l,height:p}=o;this.hdr??=new f(l,p,{type:I,samples:4}),this.ldr??=new f(l,p),this.output??=new G;const u=this.camera.parent.parent??this.camera.parent,g=[];u.traverse(n=>{n.visible&&(n instanceof y||n instanceof O||n instanceof x)&&(n.visible=!1,g.push(n))});const d=t.getRenderTarget(),c=t.shadowMap.autoUpdate;try{t.shadowMap.autoUpdate=!1,this.camera.updateMatrixWorld(),t.setRenderTarget(this.hdr),t.render(e,this.camera),this.output.render(t,this.ldr,this.hdr,0,!1)}finally{t.setRenderTarget(d),t.shadowMap.autoUpdate=c;for(const n of g)n.visible=!0}const m=this.run;t.readRenderTargetPixelsAsync(this.ldr,0,0,l,p,this.pixels).then(()=>this.encode(()=>!a.dataset.loading&&a.dataset.place===i,m)).catch(n=>console.warn("Head camera frame failed",n)).finally(()=>{this.busy=!1})}async encode(t=()=>!0,e=this.run){const s=()=>this.running&&this.run===e&&t();if(!s())return;const{width:a,height:i,quality:l}=o;this.canvas??=new OffscreenCanvas(a,i),this.canvas.getContext("2d").putImageData(new ImageData(D(this.pixels,a,i),a,i),0,0);const p=await this.canvas.convertToBlob({type:"image/jpeg",quality:l}),u=new Uint8Array(await p.arrayBuffer());s()&&(this.send(U(L(u))),this.frames+=1,this.element&&(this.element.dataset.headFrames=String(this.frames)))}dispose(){this.stop(),this.camera.removeFromParent(),this.hdr?.dispose(),this.ldr?.dispose(),this.output?.dispose()}}export{q as CameraTurn,o as HEAD_FRAME,H as HeadCamera,U as cameraMessage,D as flipRows};
