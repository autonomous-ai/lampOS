import{P as m,U as _,R as M,F as C,C as T,S as v,L as N,a as P,b as A,A as E,c as S,N as b,d as F,e as w,W as u,H as R,f as I,g as y,h as O}from"./mirror.js?v=6abb559eb979";import{i as j}from"./mirror.js?v=6abb559eb979";const l={name:"OutputShader",uniforms:{tDiffuse:{value:null},toneMappingExposure:{value:1}},vertexShader:`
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

		}`};class x extends m{constructor(){super(),this.isOutputPass=!0,this.uniforms=_.clone(l.uniforms),this.material=new M({name:l.name,uniforms:this.uniforms,vertexShader:l.vertexShader,fragmentShader:l.fragmentShader}),this._fsQuad=new C(this.material),this._outputColorSpace=null,this._toneMapping=null}render(e,t,a){this.uniforms.tDiffuse.value=a.texture,this.uniforms.toneMappingExposure.value=e.toneMappingExposure,(this._outputColorSpace!==e.outputColorSpace||this._toneMapping!==e.toneMapping)&&(this._outputColorSpace=e.outputColorSpace,this._toneMapping=e.toneMapping,this.material.defines={},T.getTransfer(this._outputColorSpace)===v&&(this.material.defines.SRGB_TRANSFER=""),this._toneMapping===N?this.material.defines.LINEAR_TONE_MAPPING="":this._toneMapping===P?this.material.defines.REINHARD_TONE_MAPPING="":this._toneMapping===A?this.material.defines.CINEON_TONE_MAPPING="":this._toneMapping===E?this.material.defines.ACES_FILMIC_TONE_MAPPING="":this._toneMapping===S?this.material.defines.AGX_TONE_MAPPING="":this._toneMapping===b?this.material.defines.NEUTRAL_TONE_MAPPING="":this._toneMapping===F&&(this.material.defines.CUSTOM_TONE_MAPPING=""),this.material.needsUpdate=!0),this.renderToScreen===!0?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(t),this.clear&&e.clear(e.autoClearColor,e.autoClearDepth,e.autoClearStencil),this._fsQuad.render(e))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const o={width:320,height:240,everyMs:500,fov:66,quality:.72};function G(n,e=Date.now()){return{timestamp:{sec:Math.floor(e/1e3),nsec:e%1e3*1e6},frame_id:"head",data:n,format:"jpeg"}}function U(n,e,t){const a=new Uint8ClampedArray(new ArrayBuffer(n.length)),i=e*4;for(let r=0;r<t;r++)a.set(n.subarray(r*i,(r+1)*i),(t-1-r)*i);return a}const D=n=>{let e="";for(let t=0;t<n.length;t+=32768)e+=String.fromCharCode(...n.subarray(t,t+32768));return btoa(e)};class B{camera=new w(o.fov,o.width/o.height,.02,12);running=!1;busy=!1;last=0;hdr;ldr;output;pixels=new Uint8Array(o.width*o.height*4);canvas;frames=0;quiet;element;send;constructor(e){this.send=e,this.camera.rotation.set(Math.PI/2,0,Math.PI),this.camera.position.set(0,.012,0)}get active(){return this.running}attach(e){e&&this.camera.parent!==e&&e.add(this.camera)}start(){this.running=!0,this.last=0}stop(){this.running=!1}render(e,t,a=performance.now()){if(this.element=e.domElement,e.domElement.dataset.headCamera=this.running?this.camera.parent?"on":"waiting":"off",!this.running||this.busy||!this.camera.parent||a-this.last<o.everyMs||this.quiet?.())return;const i=e.domElement;if(i.dataset.loading)return;const r=i.dataset.place;this.last=a,this.busy=!0;const{width:p,height:h}=o;this.hdr??=new u(p,h,{type:R,samples:4}),this.ldr??=new u(p,h),this.output??=new x;const f=this.camera.parent.parent??this.camera.parent,g=[];f.traverse(s=>{s.visible&&(s instanceof I||s instanceof y||s instanceof O)&&(s.visible=!1,g.push(s))});const d=e.getRenderTarget(),c=e.shadowMap.autoUpdate;try{e.shadowMap.autoUpdate=!1,this.camera.updateMatrixWorld(),e.setRenderTarget(this.hdr),e.render(t,this.camera),this.output.render(e,this.ldr,this.hdr,0,!1)}finally{e.setRenderTarget(d),e.shadowMap.autoUpdate=c;for(const s of g)s.visible=!0}e.readRenderTargetPixelsAsync(this.ldr,0,0,p,h,this.pixels).then(()=>this.encode(()=>!i.dataset.loading&&i.dataset.place===r)).catch(s=>console.warn("Head camera frame failed",s)).finally(()=>{this.busy=!1})}async encode(e=()=>!0){if(!this.running||!e())return;const{width:t,height:a,quality:i}=o;this.canvas??=new OffscreenCanvas(t,a),this.canvas.getContext("2d").putImageData(new ImageData(U(this.pixels,t,a),t,a),0,0);const r=await this.canvas.convertToBlob({type:"image/jpeg",quality:i});!this.running||!e()||(this.send(G(D(new Uint8Array(await r.arrayBuffer())))),this.frames+=1,this.element&&(this.element.dataset.headFrames=String(this.frames)))}dispose(){this.stop(),this.camera.removeFromParent(),this.hdr?.dispose(),this.ldr?.dispose(),this.output?.dispose()}}export{j as CameraTurn,o as HEAD_FRAME,B as HeadCamera,G as cameraMessage,U as flipRows};
