import * as T from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';

// A metre-scale studio. The table and its baked contact shadow share the
// robot's mounting frame. The floor stays horizontal as the viewer orbits.
export function studio(base: T.Vector3, forward: number, width: number, foot: number) {
  const group = new T.Group();
  group.position.copy(base);
  group.rotation.y = forward;
  const horizon = new T.Color('#52789d');
  const sky = new T.Mesh(new T.SphereGeometry(31, 32, 16), new T.ShaderMaterial({
    side: T.BackSide, depthWrite: false, toneMapped: false,
    uniforms: { horizon: {value: horizon}, zenith: {value: new T.Color('#081e49')} },
    vertexShader: `
      varying vec3 ray;
      void main() {
        ray = (modelMatrix * vec4(position, 1.)).xyz - cameraPosition;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.);
      }`,
    fragmentShader: `
      uniform vec3 horizon, zenith;
      varying vec3 ray;
      void main() {
        float t = smoothstep(-.018, .14, normalize(ray).y);
        gl_FragColor = vec4(mix(horizon,zenith,t),1.);
        #include <colorspace_fragment>
      }`,
  }));
  group.add(sky);
  const tiles = document.createElement('canvas');
  tiles.width = tiles.height = 128;
  const ink = tiles.getContext('2d')!;
  ink.fillStyle = '#486485';
  ink.fillRect(0,0,128,128);
  ink.fillStyle = '#304966';
  ink.fillRect(0,0,64,64);
  ink.fillRect(64,64,64,64);
  const map = new T.CanvasTexture(tiles);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.repeat.setScalar(60);
  map.anisotropy = 4;
  const floor = new T.Mesh(new T.PlaneGeometry(48,48), new T.MeshStandardMaterial({map, roughness: .9}));
  floor.rotation.x = -Math.PI / 2;
  floor.position.y = -.72;
  floor.receiveShadow = true;
  group.add(floor);

  const top = new T.Mesh(new RoundedBoxGeometry(.84, .036, .56, 3, .012),
    new T.MeshPhysicalMaterial({ color: '#c9d4dd', roughness: .77 }));
  top.position.y = foot - .018;
  top.castShadow = top.receiveShadow = true;
  group.add(top);
  const metal = new T.MeshStandardMaterial({ color:'#526781', roughness:.46, metalness:.34 });
  const post = new T.CylinderGeometry(.021,.018,.69,16);
  for (const x of [-.36,.36]) for (const z of [-.22,.22]) {
    const leg = new T.Mesh(post, metal);
    leg.position.set(x,-.375,z);
    leg.castShadow = true;
    group.add(leg);
  }

  // A tight penumbra for the base, plus a broad falloff opposite the key.
  // The same texture provides contact on machines without screen-space AO.
  const shade = document.createElement('canvas');
  shade.width = shade.height = 256;
  const ctx = shade.getContext('2d')!;
  for (const [blur, alpha, x, y] of [[25,.32,18,-16],[8,.52,2,-2],[2,.82,0,0]]) {
    ctx.filter = 'blur(' + blur + 'px)';
    ctx.fillStyle = 'rgba(8,17,31,' + alpha + ')';
    ctx.beginPath();
    ctx.roundRect(64+x,64+y,128,128,15);
    ctx.fill();
  }
  const contact = new T.Mesh(new T.PlaneGeometry(width*2,width*2), new T.MeshBasicMaterial({
    map:new T.CanvasTexture(shade), transparent:true, depthWrite:false, polygonOffset:true,
    polygonOffsetFactor:-1, polygonOffsetUnits:-1,
  }));
  contact.rotation.x = -Math.PI/2;
  contact.position.y = foot + .0002;
  group.add(contact);
  return { group, fog: new T.Fog(horizon, 2.2, 12) };
}
