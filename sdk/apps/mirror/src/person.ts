import * as T from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { KTX2Loader } from 'three/examples/jsm/loaders/KTX2Loader.js';
import { MeshoptDecoder } from 'meshoptimizer/decoder';

export const actions = ['sit', 'type', 'lean', 'stand', 'walk', 'wave', 'talk', 'look'] as const;
export type Action = typeof actions[number];
const { sin, PI } = Math;
const { smoothstep, lerp, clamp } = T.MathUtils;

type Clip = { duration: number; tracks: Record<string, number[]> };
type Motion = Record<'walk'|'sit'|'stand'|'seated'|'idle'|'talk'|'speak', Clip>;

// The exporter samples positions and angles at 20 Hz, in millimetres and milliradians.
function sample(clip: Clip, track: string, phase: number) {
  const keys = clip.tracks[track];
  const cursor = clamp(phase,0,1) * (keys.length-1);
  const i = Math.floor(cursor);
  return lerp(keys[i], keys[i+1] ?? keys[i], cursor-i) / 1000;
}

// The rig faces local +Z with arms along ±X. Pose the arms in the torso's
// parent frame so that leaning doesn't also rotate the hands off the keys.
export function place(model: T.Group, chair: T.Object3D, robot: T.Vector3) {
  const motion: Motion = model.userData.motion;
  const bones = new Map<string,T.Object3D>();
  const faces: T.Mesh[] = [];
  model.traverse(node => {
    bones.set(node.name, node);
    if (node instanceof T.Mesh) {
      node.frustumCulled = false;
      node.castShadow = node.receiveShadow = true;
      if (node.morphTargetDictionary) faces.push(node);
    }
  });
  const bone = (name: string) => bones.get(name)!;
  const pelvis = bone('pelvis');
  const hip = pelvis.position.y;
  const head = bone('head');
  const direction = new T.Vector3();
  const q = new T.Quaternion(), angles = new T.Euler();
  const seat = chair.position.clone();
  const yaw = chair.rotation.y;
  const forward = new T.Vector3(Math.sin(yaw),0,Math.cos(yaw));
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  let action: Action = 'type', elapsed = 0, clock = 0;
  let target: T.Vector3 | null = null;
  let standing = false, up = 0, lean = 0, typing = 1, wave = 0, talk = 0, turn = 0, nod = 0;

  let gazeAge = 0, nextBlink = 3.8, blinkIndex = 0, nextGlance = 24;
  let glance = false;
  function lookAt(point: T.Vector3|null) {
    target = point;
    gazeAge = 0;
  }
  function play(next: Action) {
    action = next;
    lookAt(['wave','talk','look'].includes(next) ? robot : null);
    glance = false;
    nextGlance = clock + 24;
    elapsed = 0;
    if (['sit','type','lean'].includes(next)) standing = false;
    if (next === 'stand' || next === 'walk') standing = true;
    if (next === 'walk') up = 1;
  }

  function update(seconds: number) {
    const dt = clamp(seconds,0,.1);
    elapsed += dt;
    if (!reduced) clock += dt;
    const t = clock;
    const ease = reduced ? 1 : 1-Math.exp(-12*dt); // 95% of a change in .25 s
    const transition = standing ? motion.stand : motion.sit;
    up = reduced ? +standing : clamp(up + (standing ? dt : -dt) / transition.duration, 0, 1);
    const phase = standing ? up : 1-up;
    const rise = clamp((sample(transition,'height',phase)-.542)/.335,0,1);
    const bend = sample(transition,'pitch',phase) - lerp(.226,.146,rise);
    lean = lerp(lean, +(action === 'lean'), ease);
    typing = lerp(typing, +(action === 'type') * (1-rise), ease);
    wave = lerp(wave, action === 'wave' ? 1-smoothstep(elapsed,2,2.6) : 0, ease);
    talk = lerp(talk, +(action === 'talk'), ease);
    const beat = t % 6.7;
    const pause = smoothstep(beat,4.5,4.85) * (1-smoothstep(beat,6.1,6.6));
    const striking = reduced ? 0 : typing*(1-pause);
    if (action === 'type' && !target && t >= nextGlance) {
      glance = true;
      lookAt(robot);
      nextGlance = t+30+7*sin(t);
    }
    gazeAge += dt;
    if (glance && gazeAge > 1.65) { glance = false; lookAt(null); }
    if (t > nextBlink+.13) nextBlink += [3.2,5.5,2.6,4.4][blinkIndex++ % 4];

    // Walk one and a half strides. The source root and feet share a clock,
    // so a planted foot cancels the root's forward travel.
    const cycles = Math.min(1.5, elapsed / motion.walk.duration);
    const stepAt = (key: string) => sample(motion.walk,key,cycles%1);
    const walk = action === 'walk' && !reduced ? 1-smoothstep(cycles,1.25,1.5) : 0;
    const stride = sample(motion.walk,'distance',1);
    const idle = standing ? motion.idle : motion.seated;
    const breath = sample(idle,'pitch',(t/idle.duration)%1)-sample(idle,'pitch',0);
    const voice = standing ? motion.speak : motion.talk;
    const speech = (key:string) => sample(voice,key,(t/voice.duration)%1);
    chair.position.copy(seat).addScaledVector(forward, -.35*smoothstep(up,0,.55));
    model.position.copy(seat).addScaledVector(forward, .035+.065*rise+.105*bend);
    if (walk) model.position.x += (1.5-Math.floor(cycles))*stride-stepAt('distance');
    model.rotation.y = lerp(yaw,1.5*PI,walk);
    pelvis.position.x = walk*stepAt('sway');
    const footDrop = (side:string) => Math.sqrt(.856**2-stepAt('reach_'+side)**2)+stepAt('lift_'+side);
    pelvis.position.y = lerp(lerp(.554,hip+.023,rise),Math.min(footDrop('l'),footDrop('r')),walk);
    const pitch = .18*typing - .12*lean + .64*bend + .4*breath + .006*sin(t*2.1);
    bone('spine_01').rotation.x = pitch;
    bone('spine_03').rotation.y = .14*turn + .035*talk*sin(t*3);

    let x = 0, y = .16*typing;
    if (target) {
      head.getWorldPosition(direction).sub(target).negate();
      direction.applyAxisAngle(T.Object3D.DEFAULT_UP,-model.rotation.y);
      x = clamp(Math.atan2(direction.x,direction.z),-1.12,1.12);
      y = clamp(Math.atan2(-direction.y,Math.hypot(direction.x,direction.z))-pitch,-.45,.58);
    }
    if (!target || gazeAge >= .4 || reduced) {
      turn = lerp(turn,x,ease);
      nod = lerp(nod,y,ease);
    }
    for (const side of ['l','r']) {
      const eye = bone('eye_'+side);
      eye.rotation.x = lerp(eye.rotation.x,clamp(y-nod,-.23,.23),ease);
      eye.rotation.y = lerp(eye.rotation.y,clamp(x-turn,-.33,.33),ease);
    }
    bone('neck_01').rotation.set(.45*nod,.42*turn,0);
    head.rotation.set(.55*nod+talk*(speech('nod')-sample(voice,'nod',0)+.03*sin(5*t)),.44*turn+.02*sin(1.3*t),.025*sin(t));

    for (const s of [-1,1]) {
      const suffix = s === 1 ? '_l' : '_r';
      const joint = (name: string) => bone(name+suffix);
      // Solve knee flexion from the clip ankle targets and this rig's leg lengths.
      const reachZ = lerp(.40*(1-rise)-.10*bend,stepAt('reach'+suffix),walk);
      const drop = pelvis.position.y-lerp(.099,stepAt('lift'+suffix),walk);
      const flex = Math.acos(clamp(Math.hypot(drop,reachZ)/.856,0,1));
      const thigh = -Math.atan2(reachZ,drop)-flex;
      joint('thigh').rotation.x = thigh+.08*walk;
      joint('calf').rotation.x = 2*flex-.11*walk;
      joint('foot').rotation.x = -thigh-2*flex-walk*(stepAt('roll'+suffix)+.06)*5;
      const step = walk*(.12-stepAt('arm'+suffix))*5;
      const hello = s < 0 ? wave : 0;
      const gesture = talk*clamp((speech(s>0?'left':'right')-.2)*4.3,0,1);
      const tap = striking*.018*sin(t*15+s) + typing*pause*.022;
      const rest = rise*(1-hello)*(1-gesture);
      const upper = joint('upperarm');
      const lower = joint('lowerarm');
      const hand = joint('hand');
      const reach = typing*.29+.23*gesture+.32*bend-.34*step;
      upper.quaternion.setFromEuler(angles.set(0,-s*(1.34-.95*hello),s*(-1.42+reach+.7*hello),'YXZ'));
      upper.quaternion.premultiply(q.setFromAxisAngle(T.Object3D.DEFAULT_UP,-bone('spine_03').rotation.y));
      upper.quaternion.premultiply(q.setFromEuler(angles.set(-pitch,0,0)));
      const relative = (node:T.Object3D, az:number, elevation:number, roll:number) => {
        q.setFromEuler(angles.set(roll,-s*az,s*elevation,'YZX'));
        node.quaternion.copy(model.quaternion).multiply(q);
        node.quaternion.premultiply(node.parent!.getWorldQuaternion(q).invert());
      };
      relative(lower,1.95-.79*hello, .15+.09*typing+tap+.62*gesture+1.14*hello
        -1.33*rest-.27*step, s*(.2+.9*hello));
      relative(hand,1.78-.35*hello,-.16+tap+.49*gesture+hello*(1.58+.24*sin(9*t))
        -1.16*rest-.16*step,s*(1.4*hello+.9*rest));
      for (const [i,name] of ['index','middle','ring','pinky'].entries()) {
        joint(name+'_01').rotation.z = -s*(.11+.09*striking*sin(18*t+i*2+s)+.21*rise)*(1-hello);
        joint(name+'_02').rotation.z = -s*(.32+.24*rise)*(1-hello);
      }
    }
    for (const mesh of faces) {
      const set = (key:string,v:number) => {
        const index = mesh.morphTargetDictionary![key];
        if (index !== undefined) mesh.morphTargetInfluences![index] = v;
      };
      for (const side of ['Left','Right']) {
        set('eyeBlink'+side,Math.max(0,1-10*Math.abs(t-nextBlink)));
        set('mouthSmile'+side,.13+.38*wave);
      }
      set('jawOpen',talk*(.16+.11*sin(17*t)+.05*sin(27*t)));
    }
  }
  return { play, update, lookAt(point:T.Vector3|null) { glance = false; lookAt(point); } };
}

// Wait for the actual room props before moving anything. A failed model load
// leaves the ordinary morning scene intact.
export async function morningPerson(scene:T.Scene, renderer:T.WebGLRenderer, requested:string, disposed:()=>boolean) {
  const ktx = new KTX2Loader().detectSupport(renderer);
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).setKTX2Loader(ktx);
  const { scene:model } = await loader.loadAsync('person.glb').finally(() => ktx.dispose());
  if (disposed()) throw Error('Morning room closed');
  const prop = (name:string) => scene.getObjectByName(name+'_prop')!;
  const chair = prop('dining_chair_02');
  chair.position.set(.19,-.73,.69);
  chair.rotation.y = Math.PI+.41;
  const laptop = prop('classic_laptop');
  laptop.position.set(-.058,0,.116);
  laptop.rotation.y = .41;
  prop('mug').position.set(-.34,0,.17);
  prop('binder_notebook').position.set(.49,0,.12);
  scene.add(model);
  const person = place(model,chair,new T.Vector3(-.42,.24,-.1));
  const action = actions.find(a => a === requested) ?? 'type';
  person.play(action);
  person.update(0);
  renderer.domElement.dataset.person = action;
  return person;
}
