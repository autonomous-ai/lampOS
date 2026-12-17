// Light in the air between the viewer and the first solid surface. Trace back
// to the opening in the wall in metres, so the shafts stay put during orbit.
import * as T from 'three';
import { ShaderPass } from 'three/examples/jsm/postprocessing/ShaderPass.js';

const windowLight = `
  float sun(vec3 p) {
    float z = p.z + .36;
    vec2 q = p.xy + vec2(-1.28, .79) * z;
    vec2 edge = abs(q - vec2(-1.21,.89));
    float frame = smoothstep(.0, .065, edge.x) * smoothstep(.0, .07, abs(q.y - .65));
    return frame * (1. - smoothstep(.575, .68, edge.x)) *
      (1. - smoothstep(.66, .745, edge.y)) * smoothstep(0., .08, z) *
      (1. - smoothstep(.25, .85, z));
  }`;

export class Morning extends ShaderPass {
  needsDepthTexture = true;
  private lamp = new T.Vector3();
  focus(camera: T.PerspectiveCamera, enabled: boolean, head: T.Object3D | undefined, sun: number) {
    this.uniforms.sunScale.value = sun;
    this.uniforms.steps.value = enabled ? 12 : 8;
    if (head) head.getWorldPosition(this.lamp);
    else this.lamp.set(-0.42, 0.20, -0.1);
    this.uniforms.focalDistance.value = enabled ?
      -this.lamp.applyMatrix4(camera.matrixWorldInverse).z : 0;
  }
  setDepthTexture(depth: T.DepthTexture) { this.uniforms.depthMap.value = depth; }
  constructor(camera: T.PerspectiveCamera) {
    super({
      uniforms: {
        steps: {value: 12}, sunScale: {value: 1}, focalDistance: { value: 0 }, tDiffuse: { value: null }, depthMap: { value: null },
        unproject: { value: null }, world: { value: null },
      },
      vertexShader: `
        varying vec2 at;
        void main(){ at = uv; gl_Position = vec4(position.xy,0.,1.); }`,
      fragmentShader: `
        varying vec2 at;
        uniform sampler2D tDiffuse, depthMap;
        uniform mat4 unproject, world;
        uniform float focalDistance, sunScale;
        uniform int steps;
        ${windowLight}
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
        }`,
    });
    this.uniforms.unproject.value = camera.projectionMatrixInverse;
    this.uniforms.world.value = camera.matrixWorld;
  }
}

export function dust() {
  const points = new T.BufferGeometry();
  const seeds = new Float32Array(250 * 3);
  for (let i=0; i<seeds.length; i++) seeds[i] = T.MathUtils.seededRandom(i + 53);
  points.setAttribute('position', new T.BufferAttribute(seeds, 3));
  const material = new T.ShaderMaterial({
    transparent: true, depthWrite: false, blending: T.AdditiveBlending,
    uniforms: { seconds: { value: 0 } },
    vertexShader: `
      uniform float seconds;
      varying float opacity;
      ${windowLight}
      void main(){
        vec3 p = position * vec3(.95,.62,.8) - vec3(.88,-.01,.32);
        p.x += .04 * sin(seconds*.12 + position.y * 36.);
        p.y += .024 * cos(seconds*.21 + position.z * 40.);
        opacity = sun(p) * (.42 + .20 * sin(seconds*1.6 + position.x*54.));
        vec4 v = modelViewMatrix * vec4(p,1.);
        gl_Position = projectionMatrix * v;
        gl_PointSize = clamp(2.1 / -v.z, 1., 4.);
      }`,
    fragmentShader: `
      varying float opacity;
      void main(){
        float mask = 1. - smoothstep(.0,.5,length(gl_PointCoord - .5));
        gl_FragColor = vec4(1.,.87,.63,opacity * mask);
      }`,
  });
  const dust = new T.Points(points,material);
  dust.frustumCulled = false;
  return dust;
}

// Three thin plumes in the air above the cup. Each wisp widens as it rises.
export function steam() {
  const material = new T.ShaderMaterial({
    transparent:true, depthWrite:false, side:T.DoubleSide,
    uniforms: { seconds: { value:0 } },
    vertexShader: `
      varying vec2 at;
      void main(){
        at = uv;
        vec4 centre = modelViewMatrix * vec4(0.,0.,0.,1.);
        gl_Position = projectionMatrix * (centre + vec4(position.xy,0.,0.));
      }`,
    fragmentShader: `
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
      }`,
  });
  const plume = new T.Mesh(new T.PlaneGeometry(.135,.16),material);
  plume.position.set(-.205,.165,.127);
  return plume;
}
