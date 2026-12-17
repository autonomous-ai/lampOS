import * as T from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { KTX2Loader } from 'three/examples/jsm/loaders/KTX2Loader.js';
import { MeshoptDecoder } from 'meshoptimizer/decoder';
import { clone } from 'three/examples/jsm/utils/SkeletonUtils.js';
import { Moves, postureMoves, sceneMoves, seatedMoves, type SceneMove } from './moves.ts';
import { babble, mouthAt, track, type Track } from './speech.ts';

export const actions = ['sit', 'type', 'lean', 'stand', 'walk', 'wave', 'talk', 'look', ...sceneMoves] as const;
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
/** How far a body reaches from its pelvis, in metres, for culling. */
export const BODY_RADIUS = 1.7;

export function place(model: T.Group, chair: T.Object3D, robot: T.Vector3, animations: T.AnimationClip[] = [], phase = 0) {
  const motion: Motion = model.userData.motion;
  const bones = new Map<string,T.Object3D>();
  const faces: T.Mesh[] = [];
  const registered: WornEntry[] = [];
  // Each frame starts from the bind pose, so clips and aimed moves never leak into the next pose.
  const bind = new Map<T.Object3D,T.Quaternion>();
  model.traverse(node => {
    bones.set(node.name, node);
    if (((node as T.Bone).isBone || node.name === 'pelvis') && !/^eye_/.test(node.name)) bind.set(node, node.quaternion.clone());
    if (node instanceof T.Mesh) {
      // Culled by a sphere around the body that follows the pelvis (bounds() below), not by the bind pose's.
      node.frustumCulled = node instanceof T.SkinnedMesh;
      node.receiveShadow = true;
      const shadow = !shadowless(node.name);
      node.castShadow = shadow;
      const material = node.material as T.MeshPhysicalMaterial;
      if (material.isMeshPhysicalMaterial) {
        material.userData.sheen ??= material.sheen;
        material.userData.clearcoat ??= material.clearcoat;
        const entry = { material, sheen: material.userData.sheen, clearcoat: material.userData.clearcoat, mesh: node, shadow };
        worn.add(entry);
        registered.push(entry);
        if (lowQuality) { material.sheen = material.clearcoat = 0; node.castShadow = false; }
      }
      if (node.morphTargetDictionary) faces.push(node);
    }
  });
  const bone = (name: string) => bones.get(name)!;
  const moves = new Moves(model, animations, bone, phase);
  const isMove = (a: Action): a is SceneMove => (sceneMoves as readonly string[]).includes(a);
  // A walk-in with luggage: from 2.4 m to the right, at the walk clip's own pace (no sliding feet).
  const arrive = 2.4, pace = (model.userData.clips?.walk?.speed as number | undefined) ?? 1;
  const pelvis = bone('pelvis');
  const hip = pelvis.position.y;
  const hipRest = pelvis.position.clone();
  // This body's own leg: hip to knee to ankle, and the ankle's height, measured in the bind pose (each look differs).
  model.updateMatrixWorld(true);
  const where = (name: string) => bone(name).getWorldPosition(new T.Vector3()).sub(model.position);
  const leg = where('thigh_l').distanceTo(where('calf_l')) + where('calf_l').distanceTo(where('foot_l')) || .856;
  const ankle = where('foot_l').y || .099;
  model.rotation.order = 'YXZ'; // a pitch (the plank) tips the body along its own facing
  const head = bone('head');
  const direction = new T.Vector3();
  const q = new T.Quaternion(), angles = new T.Euler();
  const seat = chair.position.clone();
  let yaw = chair.rotation.y;
  const forward = new T.Vector3(Math.sin(yaw),0,Math.cos(yaw));
  // Where the person is going (setSpot): eased toward each frame, so a stage that moves them in steps reads as a walk.
  const goal = seat.clone();
  let goalYaw = yaw, chairOn = true;
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // `phase` (seconds) offsets this person's breathing, typing bursts, blinks and loops, so a group never moves in unison.
  let action: Action = 'type', elapsed = 0, clock = phase;
  let target: T.Vector3 | null = null;
  let standing = false, up = 0, lean = 0, typing = 1, wave = 0, talk = 0, turn = 0, nod = 0;

  let gazeAge = 0, nextBlink = phase + 3.8, blinkIndex = 0, nextGlance = phase + 24;
  // A line being spoken (say): its mouth track and when it started; talk with no words babbles.
  let speech: { track: Track; start: number } | null = null, chatter: Track | null = null;
  let mouth = { weights: {} as Record<string, number>, open: 0, onset: 0 };
  let glance = false;
  function lookAt(point: T.Vector3|null) {
    target = point;
    gazeAge = 0;
  }
  let posed = false;  // whether any action has set sitting or standing yet
  function play(next: Action) {
    const first = !posed;
    posed = true;
    action = next;
    lookAt(['wave','talk','look'].includes(next) ? robot : null);
    glance = false;
    nextGlance = clock + 24;
    elapsed = 0;
    if (['sit','type','lean'].includes(next)) standing = false;
    if (next === 'stand' || next === 'walk') standing = true;
    if (next === 'walk') up = 1;
    if (isMove(next)) {
      // A yawn or a laugh keeps the posture; someone who starts with one stands (a seat is asked for with sit).
      if (!postureMoves.includes(next)) standing = !seatedMoves.includes(next);
      else if (first) { standing = true; up = 1; }
      if (next === 'luggage' || next === 'plank') up = 1;
      moves.play(next);
    } else if (!['wave','talk','look'].includes(next) || moves.current) moves.play(undefined);
  }

  function update(seconds: number) {
    const dt = clamp(seconds,0,.1);
    for (const [node, q] of bind) node.quaternion.copy(q);
    pelvis.position.copy(hipRest);
    model.rotation.x = 0;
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
    const voiced = (key:string) => sample(voice,key,(t/voice.duration)%1);
    if (!seat.equals(goal) || yaw !== goalYaw) {
      const k = reduced ? 1 : 1-Math.exp(-6*dt);
      seat.lerp(goal, k);
      yaw += Math.atan2(Math.sin(goalYaw-yaw), Math.cos(goalYaw-yaw)) * (reduced ? 1 : 1-Math.exp(-5*dt));
      forward.set(Math.sin(yaw),0,Math.cos(yaw));
    }
    if (chairOn) chair.position.copy(seat).addScaledVector(forward, -.35*smoothstep(up,0,.55));
    model.position.copy(seat).addScaledVector(forward, .035+.065*rise+.105*bend);
    if (walk) model.position.x += (1.5-Math.floor(cycles))*stride-stepAt('distance');
    model.rotation.y = lerp(yaw,1.5*PI,walk);
    pelvis.position.x = walk*stepAt('sway');
    const footDrop = (side:string) => Math.sqrt(leg**2-stepAt('reach_'+side)**2)+stepAt('lift_'+side);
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
    if (speech && t - speech.start > speech.track.seconds + .3) speech = null;
    if (!speech && talk > .05 && !reduced) {
      chatter ??= babble(6, 7);
      mouth = mouthAt(chatter, t % chatter.seconds);
    } else mouth = speech && !reduced ? mouthAt(speech.track, t - speech.start) : { weights: {}, open: 0, onset: 0 };
    const speaking = speech ? 1 : talk;
    head.rotation.set(.55*nod+talk*(voiced('nod')-sample(voice,'nod',0))+.05*mouth.onset*speaking,.44*turn+.02*sin(1.3*t),.025*sin(t));

    for (const s of [-1,1]) {
      const suffix = s === 1 ? '_l' : '_r';
      const joint = (name: string) => bone(name+suffix);
      // Solve knee flexion from the clip ankle targets and this rig's leg lengths.
      const reachZ = lerp(.40*(1-rise)-.10*bend,stepAt('reach'+suffix),walk);
      const drop = pelvis.position.y-lerp(ankle,stepAt('lift'+suffix),walk);
      const flex = Math.acos(clamp(Math.hypot(drop,reachZ)/leg,0,1));
      const thigh = -Math.atan2(reachZ,drop)-flex;
      joint('thigh').rotation.x = thigh+.08*walk;
      joint('calf').rotation.x = 2*flex-.11*walk;
      joint('foot').rotation.x = -thigh-2*flex-walk*(stepAt('roll'+suffix)+.06)*5;
      const step = walk*(.12-stepAt('arm'+suffix))*5;
      const hello = s < 0 ? wave : 0;
      const gesture = talk*clamp((voiced(s>0?'left':'right')-.2)*4.3,0,1);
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
    if (moves.current) {
      const walking = moves.current === 'luggage' && elapsed * pace < arrive && !reduced;
      if (moves.current === 'luggage') {
        const left = walking ? arrive - elapsed * pace : 0;
        model.position.x += left;
        model.rotation.y = lerp(yaw, 1.5*PI, smoothstep(left, 0, .35));
      }
      moves.update(dt, t, walking);
    }
    for (const mesh of faces) {
      const set = (key:string,v:number) => {
        const index = mesh.morphTargetDictionary![key];
        if (index !== undefined) mesh.morphTargetInfluences![index] = v;
      };
      for (const side of ['Left','Right']) {
        set('eyeBlink'+side,Math.max(moves.face.shut,1-10*Math.abs(t-nextBlink)));
        set('mouthSmile'+side,Math.max(.13+.38*wave,.75*moves.face.smile));
      }
      // The line's visemes, the jaw with them, and the brows on a question or an exclamation near its end.
      const w = mouth.weights;
      set('jawOpen', Math.max(.45*mouth.open, .8*moves.face.jaw));
      for (const shape of ['aa_02','ey_eh_uh_04','y_iy_ih_ix_06','ow_08','w_uw_07']) set(shape, .95*(w[shape] ?? 0));
      for (const side of ['Left','Right']) set('mouthPress'+side, .7*(w.mouthPress ?? 0));
      const ending = speech ? smoothstep(t - speech.start, speech.track.seconds - .8, speech.track.seconds) : 0;
      const lift = speech ? (speech.track.question ? .6*ending : speech.track.exclaim ? .4*ending : 0) + .15*mouth.onset : .1*mouth.onset;
      set('browInnerUp', lift);
      for (const side of ['Left','Right']) set('browOuterUp'+side, .7*lift);
    }
    bounds();
  }
  // Each mesh is culled by one sphere around the whole body, centred on the pelvis wherever the pose or the walk took
  // it. Its radius is more than the longest bone chain (pelvis to fingertip, 1.4 m) reaches in any pose, so a person
  // outside a camera's view (or the shadow's) costs no draws there, and one partly inside is never cut.
  const skinned: T.SkinnedMesh[] = [];
  model.traverse(node => { if (node instanceof T.SkinnedMesh) skinned.push(node); });
  const centre = new T.Vector3(), local = new T.Vector3(), scale = new T.Vector3();
  function bounds() {
    pelvis.getWorldPosition(centre);
    for (const mesh of skinned) {
      mesh.updateWorldMatrix(true, false);
      mesh.boundingSphere ??= new T.Sphere();
      mesh.boundingSphere.center.copy(mesh.worldToLocal(local.copy(centre)));
      mesh.boundingSphere.radius = BODY_RADIUS / Math.max(1e-6, mesh.getWorldScale(scale).x);
    }
  }
  /** Move the person's spot (floor position, or a raised one for a high seat; heading in radians); eased, so a walk
      between spots stays smooth.
      `jump` places them at once. The chair (or invisible spot) no longer follows once moved away from it. */
  function setSpot(position: T.Vector3Like, heading: number, jump = false) {
    goal.set(position.x, position.y, position.z);
    goalYaw = heading;
    chairOn = false;
    if (jump) { seat.copy(goal); yaw = heading; forward.set(Math.sin(yaw),0,Math.cos(yaw)); }
  }
  /** Speak `text` (or stop, with null): the mouth follows the words over `seconds` (by default an unhurried pace),
      the head nods with each word and the brows rise on a question. The pose stays as it is. */
  /** Walk (stroll) at this many metres a second: the stride matches, so the feet stay planted. */
  function walkSpeed(metresPerSecond: number) { moves.stride(metresPerSecond, pace); }
  function say(text: string | null, seconds?: number) {
    speech = text ? { track: track(text, seconds), start: clock } : null;
  }
  // Someone right in front of the viewer's camera fades away instead of filling the frame with a blurred shoulder:
  // see-through only while fading (a narrow band), solid again beyond it; the robot's own camera always sees them
  // whole (fade(null)).
  const near = ['head', 'pelvis', 'hand_l', 'hand_r', 'spine_03'].map(bone);
  const solid = new Set<T.MeshPhysicalMaterial>(), cards = new Set<T.MeshPhysicalMaterial>();
  model.traverse(node => {
    if (!(node instanceof T.Mesh) || !(node.material as T.MeshPhysicalMaterial).isMeshPhysicalMaterial) return;
    const material = node.material as T.MeshPhysicalMaterial;
    if (material.alphaTest > 0) cards.add(material);
    else solid.add(material);
  });
  let shown = 1;
  const at = new T.Vector3();
  function fade(camera: T.Camera | null) {
    let k = 1;
    if (camera) {
      let d = Infinity;
      for (const b of near) d = Math.min(d, b.getWorldPosition(at).distanceTo(camera.position));
      k = smoothstep(d, .35, .6);
    }
    if (k === shown) return;
    shown = k;
    for (const m of solid) { m.opacity = k; m.transparent = k < 1; }
    for (const m of cards) m.opacity = k;
    model.visible = k > .02;
  }
  /** Unregister this person from the quality level and free their props (leave() calls it). */
  function release() {
    for (const entry of registered) worn.delete(entry);
    registered.length = 0;
    moves.dispose();
  }
  return { play, update, setSpot, say, walkSpeed, fade, release, get action() { return action; }, lookAt(point:T.Vector3|null) { glance = false; lookAt(point); } };
}

// The art direction's shading for three.js 0.187: physical skin with a soft
// sheen, knit and wool that catch the sun, clear eyes and hair cards smoothed by
// multisampling instead of sorted blending.
/** The sweater's default colour: sage, as the art direction's owner wears it. */
export const SAGE = '#46503f';
/** The material colour that makes a top dyed `base` (in the GLB) look `wanted`: their ratio in linear light. */
export function tint(wanted: T.ColorRepresentation, base: T.ColorRepresentation = '#d6d0c4') {
  const want = new T.Color(wanted), from = new T.Color(base);
  return new T.Color(want.r / Math.max(from.r, 1e-3), want.g / Math.max(from.g, 1e-3), want.b / Math.max(from.b, 1e-3));
}

// Every person's materials and meshes, so the room's quality level can lighten them all at once.
type WornEntry = { material: T.MeshPhysicalMaterial; sheen: number; clearcoat: number; mesh: T.Mesh; shadow: boolean };
// Small parts in or against the head: their shadows never show, and each would cost a draw per person per frame.
export const shadowless = (mesh: string) => /^(eyes|eyelashes|eyebrow|teeth|tongue)/.test(mesh);
const worn = new Set<WornEntry>();
/** How many people's materials the quality level reaches now (for tests: back to its baseline once people leave). */
export const peopleRegistered = () => worn.size;

/** Wait for someone still arriving; if their room closed meanwhile, they leave at once and the arrival fails. */
export async function unlessClosed<P extends { dispose(): void }>(closed: () => boolean, arriving: Promise<P>): Promise<P> {
  const person = await arriving;
  if (closed()) { person.dispose(); throw Error('Room closed'); }
  return person;
}

/** A person leaves for good: out of the room, out of the quality registry, and their own materials and props
    disposed. The textures and geometry shared with other people of the same look stay. */
export function leave(person: { release(): void } | undefined, model: T.Object3D) {
  model.removeFromParent();
  person?.release();
  model.traverse(node => { if (node instanceof T.Mesh) (node.material as T.Material).dispose(); });
}
let lowQuality = false;
/** Low quality (an Intel Mac under load): people drop sheen, clearcoat and their sun shadows; medium and high restore them. */
export function peopleQuality(level: 'low' | 'medium' | 'high') {
  lowQuality = level === 'low';
  for (const one of worn) {
    one.material.sheen = lowQuality ? 0 : one.sheen;
    one.material.clearcoat = lowQuality ? 0 : one.clearcoat;
    one.mesh.castShadow = one.shadow && !lowQuality;
  }
}

export function dress(model: T.Object3D) {
  const base = model.userData.topBase as string | undefined;
  model.traverse(node => {
    if (!(node instanceof T.Mesh)) return;
    const old = node.material as T.MeshStandardMaterial;
    const name = old.name;
    const material = new T.MeshPhysicalMaterial({
      name, map: old.map, normalMap: old.normalMap, color: old.color, side: old.side,
      alphaTest: old.alphaTest, transparent: false, roughness: .7, metalness: 0,
    });
    const card = old.alphaTest > 0;
    // Hair cards smooth by multisampling; brows and lashes are too fine for that and keep a plain cutout.
    if (card && /eyebrow|eyelash/.test(name)) Object.assign(material, { alphaToCoverage: false, alphaTest: .3 });
    else if (card) Object.assign(material, { alphaToCoverage: true, alphaTest: .35 });
    if (name === 'body') Object.assign(material, { roughness: .55, sheen: .25, sheenRoughness: .45, sheenColor: new T.Color('#ffc8b4') });
    else if (name === 'eyes') Object.assign(material, { roughness: .3, clearcoat: 1, clearcoatRoughness: .04 });
    else if (/sweater|shirt|top|tunic/.test(name)) Object.assign(material, { roughness: .92, sheen: .7, sheenRoughness: .75, sheenColor: new T.Color('#d9d2c5'),
      color: base ? tint(model.userData.topColor ?? SAGE, base) : old.color });
    else if (/pants|trousers|jeans|skirt/.test(name)) Object.assign(material, { roughness: .86, sheen: .4, sheenRoughness: .7, sheenColor: new T.Color('#8a8780') });
    else if (/shoes|boots/.test(name)) material.roughness = .6;
    // Hair: a soft, dark sheen; a bright one turns dark hair grey under strong kitchen light.
    else if (card && !/eyelash|eyebrow/.test(name)) Object.assign(material, { roughness: .55, sheen: .22, sheenRoughness: .5, sheenColor: new T.Color('#4a3a30') });
    material.userData.person = true;
    node.material = material;
    old.dispose();
  });
}

// Wait for the actual room props before moving anything. A failed model load
// leaves the ordinary morning scene intact.
/** Compile a person's shaders off the main thread before they join the room (KHR_parallel_shader_compile where the
    browser has it), against the room's own lights, so a person arriving never freezes the picture. */
async function warm(renderer: T.WebGLRenderer, model: T.Object3D, into: T.Object3D) {
  let root: T.Object3D = into;
  while (root.parent) root = root.parent;
  try {
    await renderer.compileAsync(model, new T.PerspectiveCamera(), root instanceof T.Scene ? root : null);
  } catch { /* an older browser compiles on first draw instead */ }
}

// One download and decode per page; every person after the first is a skeleton clone sharing its meshes and textures.
/** The people's looks (scripts/person.mjs LOOKS): the owner at the desk, then the others, each its own GLB. */
import { looks, type Look } from './looks.ts';
export { looks, type Look };
const sources = new Map<Look, Promise<{ model: T.Group; animations: T.AnimationClip[] }>>();
function loadSource(renderer: T.WebGLRenderer, look: Look = 'owner') {
  let source = sources.get(look);
  if (!source) {
    source = (async () => {
      const ktx = new KTX2Loader().detectSupport(renderer);
      const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).setKTX2Loader(ktx);
      const url = look === 'owner' ? 'person.glb' : `people/${look}.glb`;
      const { scene: model, animations } = await loader.loadAsync(url).finally(() => ktx.dispose());
      dress(model);
      return { model, animations };
    })();
    sources.set(look, source);
    source.catch(() => sources.delete(look));
  }
  return source;
}

export type PersonOptions = {
  /** Where the person stands or sits, on the floor, in metres. */
  at: T.Vector3Like;
  /** The heading the person faces, in radians about +Y (0 faces +Z). */
  facing?: number;
  /** What the person glances at and turns to for wave, talk and look; by default straight ahead. */
  robot?: T.Vector3;
  /** The first action; by default 'stand'. */
  action?: Action;
  /** Another top colour for a second or third person: the knit stays, the dye changes. */
  top?: T.ColorRepresentation;
  /** Who they look like: 'owner' (the default), 'ana', 'ben', 'kim', 'elder', 'young', 'ren' or 'teen' (the youngest the CC0 maker builds). */
  look?: Look;
  /** Seconds into their own rhythm (breathing, blinks, loops); random by default so a group never moves in unison. */
  phase?: number;
};

/** A person anywhere in any room: `play(action)`, `lookAt(point)`, and call `update(seconds)` each frame (or let
    Office.addPerson do it). Seated actions sit at `at` as on a chair of ordinary height. */
export async function addPerson(scene: T.Object3D, renderer: T.WebGLRenderer, options: PersonOptions) {
  const { model: original, animations } = await loadSource(renderer, looks.includes(options.look!) ? options.look : 'owner');
  const model = clone(original) as T.Group;
  model.userData = { ...original.userData };
  // Each person owns their materials (the textures stay shared), so one can fade without the others.
  model.traverse(node => { if (node instanceof T.Mesh) node.material = (node.material as T.Material).clone(); });
  if (options.top !== undefined) {
    model.traverse(node => {
      if (node instanceof T.Mesh && /sweater|shirt|top|tunic/.test(node.material.name)) {
        node.material = node.material.clone();
        node.material.color = tint(options.top!, model.userData.topBase);
      }
    });
  }
  const spot = new T.Object3D();
  spot.position.copy(options.at);
  spot.rotation.y = options.facing ?? 0;
  const ahead = new T.Vector3(Math.sin(spot.rotation.y), 1.2, Math.cos(spot.rotation.y)).add(options.at);
  await warm(renderer, model, scene);
  scene.add(model);
  const person = place(model, spot, options.robot ?? ahead, animations, options.phase ?? Math.random() * 20);
  // Wave, talk and look keep the posture they find: someone added with one of them stands for it.
  const first = options.action ?? 'stand';
  if (['wave', 'talk', 'look'].includes(first)) person.play('stand');
  person.play(first);
  // Arrive already in that pose: settle two seconds of it before the first picture, so nobody rises from thin air.
  for (let i = 0; i < 20; i++) person.update(.1);
  return Object.assign(person, { model, dispose: (): void => { leave(person, model); } });
}

export async function morningPerson(scene:T.Object3D, renderer:T.WebGLRenderer, requested:string, disposed:()=>boolean, look?: Look) {
  const { model: original, animations } = await loadSource(renderer, look && looks.includes(look) ? look : 'owner');
  if (disposed()) throw Error('Morning room closed');
  const model = clone(original) as T.Group;
  model.userData = { ...original.userData };
  // Each person owns their materials (the textures stay shared), so one can fade without the others.
  model.traverse(node => { if (node instanceof T.Mesh) node.material = (node.material as T.Material).clone(); });
  const prop = (name:string) => scene.getObjectByName(name+'_prop')!;
  const chair = prop('dining_chair_02');
  chair.position.set(.19,-.73,.69);
  chair.rotation.y = Math.PI+.41;
  const laptop = prop('classic_laptop');
  laptop.position.set(-.058,0,.116);
  laptop.rotation.y = .41;
  prop('mug').position.set(-.34,0,.17);
  prop('binder_notebook').position.set(.49,0,.12);
  await warm(renderer, model, scene);
  if (disposed()) { leave(undefined, model); throw Error('Morning room closed'); }
  scene.add(model);
  const person = place(model,chair,new T.Vector3(-.42,.24,-.1),animations);
  const action = actions.find(a => a === requested) ?? 'type';
  person.play(action);
  person.update(0);
  renderer.domElement.dataset.person = action;
  return Object.assign(person, { model, dispose: (): void => { leave(person, model); } });
}
