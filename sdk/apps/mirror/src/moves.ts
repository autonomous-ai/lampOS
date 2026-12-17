// The person's scene moves for the scenario rooms (#11318): squats, a plank, cards at a table, a toast, dancing,
// walking in with luggage, cooking at a counter, writing at a desk and talking with hands. Clips retargeted from the
// Quaternius Universal Animation Library (CC0) drive whole-body moves; the rest are aimed on top of the procedural
// pose in person.ts by bone directions, so they hold on any rig with the mannequin bone names.
import * as T from 'three';

export const sceneMoves = ['squat', 'plank', 'cards', 'toast', 'dance', 'luggage', 'cook', 'write', 'gesture', 'stroll', 'read',
  'clap', 'laugh', 'yawn', 'stretch', 'nod'] as const;
export type SceneMove = typeof sceneMoves[number];
/** Moves that sit (the rest stand). */
export const seatedMoves: readonly SceneMove[] = ['cards', 'write', 'read'];
/** Moves of the upper body and face only: a person keeps sitting or standing as they were. */
export const postureMoves: readonly SceneMove[] = ['clap', 'laugh', 'yawn', 'stretch', 'nod'];
// The retargeted clip each clip-driven move plays (scripts/person-clips.mjs names them).
const CLIP: Partial<Record<SceneMove, string>> = { dance: 'dance', gesture: 'gesture', toast: 'drink', luggage: 'walk', stroll: 'walk' };
const FADE = 0.25;
const { sin, cos, PI } = Math;
const { clamp, smoothstep } = T.MathUtils;

const v1 = new T.Vector3(), v2 = new T.Vector3(), v3 = new T.Vector3(), q1 = new T.Quaternion(), q2 = new T.Quaternion();

/** Turn `bone` so that the direction to `child` points along `direction` (world), keeping the rest of its pose. */
export function aim(bone: T.Object3D, child: T.Object3D, direction: T.Vector3) {
  bone.updateWorldMatrix(true, true);
  const from = child.getWorldPosition(v1).sub(bone.getWorldPosition(v2)).normalize();
  q1.setFromUnitVectors(from, v3.copy(direction).normalize());
  bone.getWorldQuaternion(q2).premultiply(q1);
  bone.quaternion.copy(bone.parent!.getWorldQuaternion(q1).invert().multiply(q2));
  bone.updateWorldMatrix(false, true);
}

/** Turn a hand about its own finger direction until the line across its knuckles (index to pinky) lies along
    `across` (world), so its palm faces where it should: each other for a clap. */
export function roll(hand: T.Object3D, finger: T.Object3D, index: T.Object3D, pinky: T.Object3D, across: T.Vector3) {
  hand.updateWorldMatrix(true, true);
  const axis = finger.getWorldPosition(new T.Vector3()).sub(hand.getWorldPosition(new T.Vector3())).normalize();
  const flat = (v: T.Vector3) => v.addScaledVector(axis, -v.dot(axis)).normalize();
  const from = flat(index.getWorldPosition(new T.Vector3()).sub(pinky.getWorldPosition(new T.Vector3())));
  const to = flat(across.clone());
  const angle = Math.atan2(new T.Vector3().crossVectors(from, to).dot(axis), from.dot(to));
  const turn = new T.Quaternion().setFromAxisAngle(axis, angle);
  const world = hand.getWorldQuaternion(new T.Quaternion()).premultiply(turn);
  hand.quaternion.copy(hand.parent!.getWorldQuaternion(new T.Quaternion()).invert().multiply(world));
}

/** Bend a two-bone limb so its end reaches `goal`, the middle joint bending toward `hint` (all world). */
export function reach(top: T.Object3D, middle: T.Object3D, end: T.Object3D, goal: T.Vector3, hint: T.Vector3) {
  top.updateWorldMatrix(true, true);
  const a = top.getWorldPosition(new T.Vector3());
  const upper = middle.getWorldPosition(new T.Vector3()).distanceTo(a);
  const lower = end.getWorldPosition(new T.Vector3()).distanceTo(middle.getWorldPosition(v1));
  const toGoal = goal.clone().sub(a);
  const d = clamp(toGoal.length(), 1e-4, (upper + lower) * 0.999);
  const axis = toGoal.normalize();
  const side = hint.clone().sub(axis.clone().multiplyScalar(hint.dot(axis))).normalize();
  const along = (upper * upper - lower * lower + d * d) / (2 * d);
  const knee = a.clone().addScaledVector(axis, along).addScaledVector(side, Math.sqrt(Math.max(0, upper * upper - along * along)));
  aim(top, middle, knee.clone().sub(a));
  aim(middle, end, goal.clone().sub(knee));
}

function props() {
  const card = new T.MeshStandardMaterial({ color: '#f4f1ea', roughness: .6, side: T.DoubleSide });
  const back = new T.MeshStandardMaterial({ color: '#a3302f', roughness: .55, side: T.DoubleSide });
  const cards = new T.Group();
  for (let i = 0; i < 5; i++) {
    const face = new T.Mesh(new T.PlaneGeometry(.063, .088), i === 4 ? card : back);
    face.position.set(0, .044, 0);
    const pivot = new T.Group().add(face);
    pivot.rotation.z = (i - 2) * .16;
    pivot.position.z = i * .0006;
    cards.add(pivot);
  }
  const glassPart = new T.MeshPhysicalMaterial({ color: '#ffffff', roughness: .04, transmission: .92, thickness: .004, ior: 1.5, transparent: true, opacity: .5 });
  const wine = new T.MeshPhysicalMaterial({ color: '#e8c76a', roughness: .1, transmission: .5, transparent: true, opacity: .85 });
  const drink = new T.Mesh(new T.CylinderGeometry(.031, .028, .07, 24), wine);
  drink.position.y = -.022;
  const glass = new T.Group().add(new T.Mesh(new T.CylinderGeometry(.034, .028, .12, 24, 1, true), glassPart), drink);
  const shell = new T.MeshPhysicalMaterial({ color: '#2f4a52', roughness: .45, clearcoat: .6, clearcoatRoughness: .3 });
  const metal = new T.MeshStandardMaterial({ color: '#2a2a2a', roughness: .35, metalness: .6 });
  const suitcase = new T.Group();
  const body = new T.Mesh(new T.BoxGeometry(.36, .5, .2), shell);
  body.position.y = -.31;
  const handle = new T.Mesh(new T.BoxGeometry(.12, .018, .025), metal);
  handle.position.y = -.045;
  suitcase.add(body, handle);
  const pen = new T.Mesh(new T.CylinderGeometry(.004, .003, .14, 8), new T.MeshStandardMaterial({ color: '#1d2a44', roughness: .4 }));
  // Held near one end: the handle's grip at the origin, the rest along +Y (the bowl end in the pot).
  const spoon = new T.Mesh(new T.CylinderGeometry(.006, .004, .3, 8).translate(0, .12, 0), new T.MeshStandardMaterial({ color: '#9c7148', roughness: .7 }));
  // An open book, lying on the table in front of a seated reader (the table at the rooms' 0.73 m).
  const page = new T.MeshStandardMaterial({ color: '#f3eee2', roughness: .8, side: T.DoubleSide });
  const cover = new T.MeshStandardMaterial({ color: '#3f5f73', roughness: .6 });
  const book = new T.Group();
  for (const s of [-1, 1]) {
    const leaf = new T.Mesh(new T.BoxGeometry(.15, .012, .21), page);
    leaf.position.set(s * .077, .006, 0);
    leaf.rotation.z = -s * .05;
    book.add(leaf);
  }
  book.add(new T.Mesh(new T.BoxGeometry(.32, .004, .225), cover));
  const all = { cards, glass, suitcase, pen, spoon, book };
  for (const prop of Object.values(all)) {
    prop.visible = false;
    prop.traverse(node => { if (node instanceof T.Mesh) node.castShadow = true; });
  }
  return all;
}

export class Moves {
  readonly mixer: T.AnimationMixer;
  private clips = new Map<string, T.AnimationClip>();
  private playing?: T.AnimationAction;
  private move?: SceneMove;
  private time = 0;
  private props = props();
  private snapshot = new Map<T.Object3D, T.Quaternion>();
  private hipFrom = new T.Vector3();
  private fade = 1;
  private bone: (name: string) => T.Object3D;
  private model: T.Object3D;

  private phase: number;

  constructor(model: T.Object3D, animations: T.AnimationClip[], bone: (name: string) => T.Object3D, phase = 0) {
    this.phase = phase;
    this.model = model;
    this.bone = bone;
    this.mixer = new T.AnimationMixer(model);
    for (const clip of animations) {
      // Keep the clip's own hip height, but never its sideways sway out of the seat.
      this.clips.set(clip.name, clip);
    }
    const hand = (side: string) => bone('hand_' + side);
    hand('l').add(this.props.cards);
    hand('l').add(this.props.glass);
    hand('r').add(this.props.suitcase, this.props.pen, this.props.spoon);
    this.props.book.position.set(0, .735, .4);
    model.add(this.props.book);
  }

  get current() { return this.move; }
  /** What the move asks of the face this frame (person.ts adds it to the speech and the blinks): 0 to 1 each. */
  readonly face = { jaw: 0, smile: 0, shut: 0 };

  /** Free this person's own props and clip state (the clips themselves are shared). */
  dispose() {
    this.mixer.stopAllAction();
    this.mixer.uncacheRoot(this.model);
    for (const prop of Object.values(this.props)) {
      prop.removeFromParent();
      prop.traverse(node => {
        if (node instanceof T.Mesh) { node.geometry.dispose(); (node.material as T.Material).dispose(); }
      });
    }
  }

  /** Whether the move is driven by a whole-body clip (person.ts then only places the body). */
  get clipped() { return !!this.playing; }

  /** Seconds a clip-driven walk-in takes, and its speed in metres a second. */
  walkSpeed() { return (this.clips.get('walk')?.userData.speed as number | undefined) ?? 1; }

  /** Stride at `metresPerSecond` (a stage's walk between two spots): the walk clip speeds up or slows down to match,
      so the feet don't slide. `pace` is the clip's own speed. */
  stride(metresPerSecond: number, pace: number) {
    this.strideScale = T.MathUtils.clamp(metresPerSecond / Math.max(pace, .1), .5, 1.8);
    if (this.move === 'stroll' && this.playing) this.playing.timeScale = this.strideScale;
  }
  private strideScale = 1;

  play(move: SceneMove | undefined) {
    this.capture();
    this.move = move;
    this.time = 0;
    const name = move && CLIP[move];
    const clip = name ? this.clips.get(name) : undefined;
    const next = clip ? this.mixer.clipAction(clip) : undefined;
    if (next !== this.playing) {
      this.playing?.fadeOut(FADE);
      next?.reset().fadeIn(this.playing ? FADE : 0).play();
      // Loops start somewhere of their own (a dance floor never moves in step); a toast starts at its beginning.
      if (next && move !== 'toast' && move !== 'luggage') next.time = this.phase % next.getClip().duration;
      // The toast: the glass goes up to the others and comes back, unhurried.
      if (next) next.timeScale = move === 'toast' ? .55 : move === 'stroll' ? this.strideScale : 1;
      this.playing = next;
    }
    for (const [key, prop] of Object.entries(this.props))
      prop.visible = (key === 'cards' && move === 'cards') || (key === 'glass' && move === 'toast')
        || (key === 'suitcase' && move === 'luggage') || (key === 'pen' && move === 'write') || (key === 'spoon' && move === 'cook') || (key === 'book' && move === 'read');
  }

  private capture() {
    this.fade = 0;
    this.model.traverse(node => {
      if ((node as T.Bone).isBone || node.name === 'pelvis') this.snapshot.set(node, node.quaternion.clone());
    });
    this.hipFrom.copy(this.bone('pelvis').position);
  }

  /** After person.ts posed the body: play the clip, aim the move's limbs, hold the props, then ease in. */
  update(dt: number, clock: number, walking: boolean) {
    this.time += dt;
    if (this.playing) {
      // A walk-in only walks while it travels; then it stands with the bag beside.
      if (this.move === 'luggage') this.playing.timeScale = walking ? 1 : 0;
      this.mixer.update(dt);
    }
    const t = clock, bone = this.bone, model = this.model;
    const forward = new T.Vector3(0, 0, 1).applyQuaternion(model.getWorldQuaternion(q1));
    const up = new T.Vector3(0, 1, 0).applyQuaternion(q1);
    const right = new T.Vector3(-1, 0, 0).applyQuaternion(q1);
    const arms = (direction: (side: number) => T.Vector3, fore: (side: number) => T.Vector3) => {
      for (const s of [1, -1]) {
        const k = s > 0 ? '_l' : '_r';
        aim(bone('upperarm' + k), bone('lowerarm' + k), direction(s));
        aim(bone('lowerarm' + k), bone('hand' + k), fore(s));
      }
    };
    // Blend a move's aimed bones over the pose below by k (0 leaves the pose as it was), so a seated person's clap
    // starts from their hands on the desk and a stretch rises out of whatever they were doing.
    const over = (k: number, names: string[], pose: () => void) => {
      const before = names.map(name => bone(name).quaternion.clone());
      pose();
      names.forEach((name, i) => bone(name).quaternion.slerpQuaternions(before[i], bone(name).quaternion.clone(), k));
    };
    const ARMS = ['upperarm_l', 'lowerarm_l', 'upperarm_r', 'lowerarm_r'];
    this.face.jaw = this.face.smile = this.face.shut = 0;
    switch (this.move) {
      case 'clap': {
        // Hands meet in front of the chest about twice a second, a small nod with the claps; a rest every few seconds.
        const bout = 1 - smoothstep((this.time % 5) / 5, .75, .85) * (1 - smoothstep((this.time % 5) / 5, .95, 1));
        const k = smoothstep(this.time, 0, .4) * bout;
        const open = .5 + .5 * cos(this.time * 2 * PI * 2.2);
        over(k, [...ARMS, 'hand_l', 'hand_r'], () => {
          // The wrists go either side of a point in front of the chest, the gap opening to 24 cm and closing to the
          // palms' own thickness; fingers up and forward, palms toward each other (the knuckles' line upright).
          const fingers = forward.clone().multiplyScalar(.6).addScaledVector(up, 1).normalize();
          const centre = bone('upperarm_l').getWorldPosition(new T.Vector3()).lerp(bone('upperarm_r').getWorldPosition(new T.Vector3()), .5)
            .addScaledVector(forward, .28).addScaledVector(up, -.16).addScaledVector(fingers, -.05);
          for (const s of [1, -1]) {
            const k = s > 0 ? '_l' : '_r';
            const goal = centre.clone().addScaledVector(right, -s * (.045 + .11 * open));
            reach(bone('upperarm' + k), bone('lowerarm' + k), bone('hand' + k), goal, up.clone().negate().addScaledVector(right, -s * .7));
            aim(bone('hand' + k), bone('middle_01' + k), fingers.clone().addScaledVector(right, s * .25));
            roll(bone('hand' + k), bone('middle_01' + k), bone('index_01' + k), bone('pinky_01' + k), up);
          }
        });
        bone('head').rotateX(.06 * k * open);
        this.face.smile = .5 * k;
        break;
      }
      case 'laugh': {
        // Head back, shoulders shaking with each breath of laughter, mouth open in a smile; then it settles, and again.
        const k = smoothstep(this.time % 6, 0, .3) * (1 - smoothstep(this.time % 6, 3, 4));
        const shake = .5 + .5 * sin(this.time * 2 * PI * 4.5);
        bone('spine_03').rotateX(-.06 * k - .045 * k * shake);
        bone('head').rotateX(-.25 * k);
        for (const s of ['l', 'r']) bone('clavicle_' + s).rotateZ((s === 'l' ? 1 : -1) * .05 * k * shake);
        this.face.jaw = k * (.45 + .3 * shake);
        this.face.smile = k;
        this.face.shut = .6 * k;
        break;
      }
      case 'yawn': {
        // Once every eight seconds: the head tips back, the mouth opens wide behind a hand, the eyes close; it takes
        // four seconds and the body goes back to what it was doing.
        const y = this.time % 8;
        const k = smoothstep(y, 0, 1.2) * (1 - smoothstep(y, 3, 4));
        const mouth = bone('head').getWorldPosition(new T.Vector3()).addScaledVector(forward, .14).addScaledVector(up, -.07);
        over(k, ['upperarm_r', 'lowerarm_r', 'hand_r'], () => {
          reach(bone('upperarm_r'), bone('lowerarm_r'), bone('hand_r'), mouth, up.clone().negate().addScaledVector(right, .6));
          aim(bone('hand_r'), bone('middle_01_r'), up.clone().addScaledVector(right, -.5));
        });
        bone('spine_03').rotateX(-.08 * k);
        bone('head').rotateX(-.3 * k);
        this.face.jaw = smoothstep(y, .6, 1.6) * (1 - smoothstep(y, 2.8, 3.6));
        this.face.shut = k;
        break;
      }
      case 'nod': {
        // Yes: two nods, the second smaller, with a little smile; then still, and again after four seconds.
        const y = this.time % 4;
        const k = smoothstep(y, 0, .15) * (1 - smoothstep(y, 1.1, 1.4));
        bone('head').rotateX(.3 * k * Math.max(0, sin(y * 2 * PI * 1.6)) * (y < .62 ? 1 : .6));
        bone('neck_01').rotateX(.05 * k);
        this.face.smile = .4 * k;
        break;
      }
      case 'stretch': {
        // Both arms up overhead, the back arching, held a moment, then down again; once every seven seconds.
        const y = this.time % 7;
        const k = smoothstep(y, 0, 1.3) * (1 - smoothstep(y, 3, 4.3));
        over(k, ARMS, () => arms(s => up.clone().addScaledVector(right, -s * .18).addScaledVector(forward, .05),
          s => up.clone().addScaledVector(right, s * .25)));
        bone('spine_02').rotateX(-.08 * k);
        bone('spine_03').rotateX(-.1 * k);
        bone('head').rotateX(-.15 * k);
        this.face.jaw = .25 * k;
        this.face.shut = .8 * k;
        break;
      }
      case 'squat': {
        // Down for 1.2 s, up for 1.2 s: hips back and low, feet planted, arms out for balance.
        const depth = .5 - .5 * cos(this.time * PI / 1.2);
        const hip = bone('pelvis');
        hip.position.y -= .34 * depth;
        hip.position.z -= .1 * depth;
        bone('spine_01').rotateX(.42 * depth);
        for (const s of [1, -1]) {
          const k = s > 0 ? '_l' : '_r';
          const goal = model.localToWorld(new T.Vector3(s * .13, .085, .04));
          reach(bone('thigh' + k), bone('calf' + k), bone('foot' + k), goal, forward.clone().addScaledVector(right, -s * .25));
          aim(bone('foot' + k), bone('ball' + k), forward.clone().addScaledVector(up, -.25));
        }
        arms(s => forward.clone().multiplyScalar(.4 + .6 * depth).addScaledVector(up, -.9 + .9 * depth).addScaledVector(right, -s * .12),
          () => forward.clone().addScaledVector(up, -.2 + .2 * depth));
        break;
      }
      case 'plank': {
        // Straight from heels to head on the forearms; a tremble in the last seconds.
        model.rotation.x = PI / 2 - .2 + .004 * sin(t * 31) * smoothstep(this.time, 20, 30);
        model.updateMatrixWorld(true);
        const down = new T.Vector3(0, -1, 0);
        const ahead = new T.Vector3(0, 1, 0).applyQuaternion(model.getWorldQuaternion(q1));
        arms(s => down.clone().addScaledVector(right, -s * .08), s => ahead.clone().addScaledVector(right, s * .25));
        bone('neck_01').rotateX(-.5);
        for (const s of [1, -1]) {
          const k = s > 0 ? '_l' : '_r';
          aim(bone('thigh' + k), bone('calf' + k), ahead.clone().negate().addScaledVector(right, -s * .05));
          aim(bone('calf' + k), bone('foot' + k), ahead.clone().negate());
          aim(bone('foot' + k), bone('ball' + k), down.clone().addScaledVector(ahead, -.5));
        }
        break;
      }
      case 'cards': {
        // A fan of cards held low over the table, the other hand picking now and then.
        const pick = smoothstep((t % 7) / 7, .7, .8) * (1 - smoothstep((t % 7) / 7, .85, .95));
        // Elbows in, forearms raised: both hands meet in front of the chest, the fan between them.
        arms(s => forward.clone().multiplyScalar(.45).addScaledVector(up, -.9).addScaledVector(right, -s * .08),
          s => forward.clone().multiplyScalar(.6).addScaledVector(up, .85).addScaledVector(right, s * (.6 + (s < 0 ? .15 * pick : 0))));
        bone('head').rotateX(.25);
        break;
      }
      case 'write': {
        // The writing hand moves along a line in small loops; the other holds the page.
        const loop = new T.Vector3().addScaledVector(right, .025 * sin(t * 9) + .03 * ((t * .25) % 1))
          .addScaledVector(forward, .012 * cos(t * 9));
        arms(s => forward.clone().multiplyScalar(.7).addScaledVector(up, -.8).addScaledVector(right, -s * .25),
          s => forward.clone().addScaledVector(right, s * .55).add(s < 0 ? loop.clone().multiplyScalar(8) : new T.Vector3()).addScaledVector(up, -.12));
        bone('head').rotateX(.35);
        break;
      }
      case 'read': {
        // Head down over the book; one finger follows the line, left to right, then back to the next line.
        const line = (this.time / 4) % 1;
        const follow = new T.Vector3().addScaledVector(right, .5 - 1.2 * line).addScaledVector(forward, -.15 * Math.floor(this.time / 4 % 6) / 6);
        arms(s => forward.clone().multiplyScalar(.6).addScaledVector(up, -.85).addScaledVector(right, -s * .25),
          s => forward.clone().addScaledVector(up, -.1).addScaledVector(right, s * .45).add(s < 0 ? follow.multiplyScalar(.6) : new T.Vector3()));
        bone('spine_01').rotateX(.15);
        bone('head').rotateX(.45);
        break;
      }
      case 'cook': {
        // At the counter: the left hand steadies the pot's handle, the right stirs in slow circles; a look into the pot.
        const stir = new T.Vector3().addScaledVector(right, .3 * cos(t * 3.6)).addScaledVector(forward, .3 * sin(t * 3.6));
        arms(s => forward.clone().multiplyScalar(.7).addScaledVector(up, -.7).addScaledVector(right, -s * .12),
          s => forward.clone().addScaledVector(up, .05).addScaledVector(right, s * .3).add(s < 0 ? stir : new T.Vector3()));
        bone('spine_01').rotateX(.12);
        bone('head').rotateX(.3);
        break;
      }
      case 'luggage': {
        // The bag hangs from the right hand: that arm stays down, a little out, swinging less.
        aim(bone('upperarm_r'), bone('lowerarm_r'), up.clone().negate().addScaledVector(right, .2).addScaledVector(forward, .05 * sin(t * 4.7)));
        aim(bone('lowerarm_r'), bone('hand_r'), up.clone().negate().addScaledVector(right, .12));
        break;
      }
    }
    this.hold();
    if (this.fade < 1) {
      this.fade = Math.min(1, this.fade + dt / FADE);
      const k = smoothstep(this.fade, 0, 1);
      for (const [node, from] of this.snapshot) node.quaternion.slerpQuaternions(from, node.quaternion.clone(), k);
      bone('pelvis').position.lerpVectors(this.hipFrom, bone('pelvis').position.clone(), k);
    }
  }

  // Props sit in the palm, oriented by the hand's own direction so they follow any rig.
  private hold() {
    const bone = this.bone;
    const at = (name: string) => bone(name).getWorldPosition(new T.Vector3());
    // Place a prop in a hand with its own +Y along `axis` and its face (+Z) toward `facing`, both in world space.
    const grip = (prop: T.Object3D, side: 'l' | 'r', offset: number, axis: T.Vector3, facing: T.Vector3) => {
      if (!prop.visible) return;
      const hand = bone('hand_' + side);
      const world = at('hand_' + side).lerp(at('middle_01_' + side), offset);
      prop.position.copy(hand.worldToLocal(world));
      const y = axis.clone().normalize();
      const x = new T.Vector3().crossVectors(y, facing).normalize();
      const z = new T.Vector3().crossVectors(x, y);
      q1.setFromRotationMatrix(new T.Matrix4().makeBasis(x, y, z));
      prop.quaternion.copy(hand.getWorldQuaternion(q2).invert().multiply(q1));
    };
    const across = (side: 'l' | 'r') => at('index_01_' + side).sub(at('pinky_01_' + side)).normalize();
    const up = new T.Vector3(0, 1, 0);
    // The fan of cards stands up in the left palm, its faces toward the holder's eyes: the table sees the backs.
    if (this.props.cards.visible) {
      const toEyes = at('head').sub(at('hand_l')).normalize();
      grip(this.props.cards, 'l', .9, up.clone().addScaledVector(toEyes, -.3), toEyes);
    }
    // A pen and a spoon lie across the palm, out past the thumb: the pen tilted up to write, the spoon down into the pot.
    if (this.props.pen.visible) grip(this.props.pen, 'r', .75, across('r').addScaledVector(up, .6), up.clone().negate());
    if (this.props.spoon.visible) grip(this.props.spoon, 'r', .7, across('r').multiplyScalar(-.4).addScaledVector(up, -1), across('r'));
    // A glass and a bag stand upright whatever the hand does.
    for (const [prop, side, offset] of [[this.props.glass, 'l', 1.1], [this.props.suitcase, 'r', .9]] as const) {
      if (!prop.visible) continue;
      const hand = bone('hand_' + side), tip = bone('middle_01_' + side);
      const world = hand.getWorldPosition(new T.Vector3()).lerp(tip.getWorldPosition(new T.Vector3()), offset);
      prop.position.copy(hand.worldToLocal(world));
      prop.quaternion.copy(hand.getWorldQuaternion(q2).invert().multiply(this.model.getWorldQuaternion(q1)));
    }
  }
}
