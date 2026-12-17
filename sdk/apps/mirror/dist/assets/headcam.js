import{P as d,U as m,R as c,F as _,C as M,S as C,L as T,a as v,b as N,A as P,c as A,N as E,d as S,e as b,W as h,H as F,f as w,g as R,h as I}from"./mirror.js?v=3b960b2ec830";import{i as H}from"./mirror.js?v=3b960b2ec830";const l={name:"OutputShader",uniforms:{tDiffuse:{value:null},toneMappingExposure:{value:1}},vertexShader:`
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

		}`};class y extends d{constructor(){super(),this.isOutputPass=!0,this.uniforms=m.clone(l.uniforms),this.material=new c({name:l.name,uniforms:this.uniforms,vertexShader:l.vertexShader,fragmentShader:l.fragmentShader}),this._fsQuad=new _(this.material),this._outputColorSpace=null,this._toneMapping=null}render(e,t,s){this.uniforms.tDiffuse.value=s.texture,this.uniforms.toneMappingExposure.value=e.toneMappingExposure,(this._outputColorSpace!==e.outputColorSpace||this._toneMapping!==e.toneMapping)&&(this._outputColorSpace=e.outputColorSpace,this._toneMapping=e.toneMapping,this.material.defines={},M.getTransfer(this._outputColorSpace)===C&&(this.material.defines.SRGB_TRANSFER=""),this._toneMapping===T?this.material.defines.LINEAR_TONE_MAPPING="":this._toneMapping===v?this.material.defines.REINHARD_TONE_MAPPING="":this._toneMapping===N?this.material.defines.CINEON_TONE_MAPPING="":this._toneMapping===P?this.material.defines.ACES_FILMIC_TONE_MAPPING="":this._toneMapping===A?this.material.defines.AGX_TONE_MAPPING="":this._toneMapping===E?this.material.defines.NEUTRAL_TONE_MAPPING="":this._toneMapping===S&&(this.material.defines.CUSTOM_TONE_MAPPING=""),this.material.needsUpdate=!0),this.renderToScreen===!0?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(t),this.clear&&e.clear(e.autoClearColor,e.autoClearDepth,e.autoClearStencil),this._fsQuad.render(e))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const o={width:320,height:240,everyMs:500,fov:66,quality:.72};function O(i,e=Date.now()){return{timestamp:{sec:Math.floor(e/1e3),nsec:e%1e3*1e6},frame_id:"head",data:i,format:"jpeg"}}function x(i,e,t){const s=new Uint8ClampedArray(new ArrayBuffer(i.length)),n=e*4;for(let r=0;r<t;r++)s.set(i.subarray(r*n,(r+1)*n),(t-1-r)*n);return s}const G=i=>{let e="";for(let t=0;t<i.length;t+=32768)e+=String.fromCharCode(...i.subarray(t,t+32768));return btoa(e)};class D{camera=new b(o.fov,o.width/o.height,.02,12);running=!1;busy=!1;last=0;hdr;ldr;output;pixels=new Uint8Array(o.width*o.height*4);canvas;frames=0;quiet;element;send;constructor(e){this.send=e,this.camera.rotation.set(Math.PI/2,0,Math.PI),this.camera.position.set(0,.012,0)}get active(){return this.running}attach(e){e&&this.camera.parent!==e&&e.add(this.camera)}start(){this.running=!0,this.last=0}stop(){this.running=!1}render(e,t,s=performance.now()){if(this.element=e.domElement,e.domElement.dataset.headCamera=this.running?this.camera.parent?"on":"waiting":"off",!this.running||this.busy||!this.camera.parent||s-this.last<o.everyMs||this.quiet?.())return;this.last=s,this.busy=!0;const{width:n,height:r}=o;this.hdr??=new h(n,r,{type:F,samples:4}),this.ldr??=new h(n,r),this.output??=new y;const g=this.camera.parent.parent??this.camera.parent,p=[];g.traverse(a=>{a.visible&&(a instanceof w||a instanceof R||a instanceof I)&&(a.visible=!1,p.push(a))});const f=e.getRenderTarget(),u=e.shadowMap.autoUpdate;try{e.shadowMap.autoUpdate=!1,this.camera.updateMatrixWorld(),e.setRenderTarget(this.hdr),e.render(t,this.camera),this.output.render(e,this.ldr,this.hdr,0,!1)}finally{e.setRenderTarget(f),e.shadowMap.autoUpdate=u;for(const a of p)a.visible=!0}e.readRenderTargetPixelsAsync(this.ldr,0,0,n,r,this.pixels).then(()=>this.encode()).catch(a=>console.warn("Head camera frame failed",a)).finally(()=>{this.busy=!1})}async encode(){if(!this.running)return;const{width:e,height:t,quality:s}=o;this.canvas??=new OffscreenCanvas(e,t),this.canvas.getContext("2d").putImageData(new ImageData(x(this.pixels,e,t),e,t),0,0);const n=await this.canvas.convertToBlob({type:"image/jpeg",quality:s});this.running&&(this.send(O(G(new Uint8Array(await n.arrayBuffer())))),this.frames+=1,this.element&&(this.element.dataset.headFrames=String(this.frames)))}dispose(){this.stop(),this.camera.removeFromParent(),this.hdr?.dispose(),this.ldr?.dispose(),this.output?.dispose()}}export{H as CameraTurn,o as HEAD_FRAME,D as HeadCamera,O as cameraMessage,x as flipRows};
