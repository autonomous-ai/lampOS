// The stage: the lamp itself, on a desk in a room at night, playing what it is given. The lamp is the lamp's own model
// (public/lamp.glb, robots/lamp/hardware/cad/glb/lamp.glb at the repository's root), whose five bones are turned as the
// lamp's own description of itself says (docs/lamp.model.json, as its twin draws it, sdk/js/examples/twin): the model is
// drawn stood up, and each bone turns about its own axis by its joint's degrees from standing (body.ts). So a pose here
// is a pose there. BONES below says which bone and which way, and where this page differs.
//
// The lamp is the room's light: its ring of 32 lights (led.ts) glows on the face of its shade, and a spot from the
// head throws the ring's colour where the head looks, with the shadows of what stands on the desk. Sitting, it breathes
// a little, as a thing alive does and a machine does not. Its joints follow a move as servos do: a little behind, and
// never faster than the servo turns (SERVO_DPS). Nothing here knows of the page: it is given a canvas.

import * as THREE from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { HOME, JOINTS, type Joint, type Pose } from './body.ts';
import { LEDS, RESTING, lightAt, ringAt } from './led.ts';
import { seconds, type Motion } from './motion.ts';
import { Sounds } from './sound.ts';

/** What the page's panels cover of the canvas, in px from each edge: the lamp is framed in the middle of the rest. */
export type Room = { left: number; right: number; top: number; bottom: number };
/** Shared camera positions in metres. Hero follows the current free space. */
export const SHOTS = {
  two: { eye: [-0.35, 0.75, 1.90], target: [0.05, 0.25, 0.20] },
  visit: { eye: [0.20, 0.60, 1.50], target: [-0.35, 0.45, -0.60] },
  wide: { eye: [0.40, 1.15, 3.40], target: [-0.10, 0.35, -0.40] },
} as const;
export type Shot = 'hero' | keyof typeof SHOTS;

/** Model placement in metres, facing angle in radians from +Z, foot clearance to the housing. */
export type Mount = { base: THREE.Vector3; forward: number; width: number; foot: number };
/** Optional surroundings for the same live model, orbit controls and head light. */
export interface StageView {
  select(place: string): void;
  pixelRatio: number;
  /** Draw every refresh, even at rest (a recording is following each picture). */
  busy?: boolean;
  hdr: boolean;
  furnish(scene: THREE.Scene, renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera, wood: THREE.Texture, mount: Mount): void;
  render(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.PerspectiveCamera, idleSkips?: number): void;
  dispose(): void;
  framing: { height: number; width: number; offset: number; centerY: number; front?: boolean };
}
export type StageEvents = { onModel?: (lamp: THREE.Group, camera: THREE.PerspectiveCamera) => void; view?: StageView; onPlaying?: (id: string | null) => void; onError?: (message: string) => void };

// Which bone each joint turns, and about which axis of the bone's own a rising angle turns it: the lamp's own model's
// (docs/lamp.model.json: each joint's bone, axis and sign), a pose counted from standing. Two things are not the model's:
// - The base's turn. The model has it about +y, and says its sign is the drawing's, "until measured on a lamp". Drawn
//   so, a rising yaw turns this model to its own left (measured in this scene, stage-test.html: the face goes away from
//   whoever looks, and the lamp's right is towards them), where the lamp turns to its right with more counts
//   (docs/control.md, "the base turns right ... with more counts"). So it is -y here, and a rising roll, which turns
//   the head about its neck to the lamp's right in the model, agrees with it.
// - The head's pitch standing. The model is drawn with the arm stood up and the head where a folded lamp's is found;
//   a stood lamp holds its head higher ("its pitch about 20 degrees up on a lamp-75c9", docs/control.md), so that much
//   is added to the head's pitch here (STANDS_UP). Another lamp's stand differs by some degrees.
const STANDS_UP = 20;
const BONES: Record<Joint, { bone: string; axis: [number, number, number]; from: number }> = {
  pitch: { bone: 'wrist_pitch', axis: [-1, 0, 0], from: STANDS_UP }, roll: { bone: 'wrist_roll', axis: [0, 0, 1], from: 0 },
  yaw: { bone: 'base_yaw', axis: [0, -1, 0], from: 0 }, shoulder: { bone: 'base_pitch', axis: [1, 0, 0], from: 0 },
  elbow: { bone: 'elbow_pitch', axis: [-1, 0, 0], from: 0 },
};
const RAD = Math.PI / 180;
// The room, in metres: x to the right, y up, z towards whoever looks. The desk's top is y = 0.
const DESK = { wide: 1.56, deep: 0.76, thick: 0.034, high: 0.73 };
const LAMP_AT = new THREE.Vector3(-0.42, 0, -0.1);       // on the desk's left part
const LAMP_FACES = 0.36;                                  // rad the lamp is turned from the desk's length towards whoever looks
const WALL_Z = -DESK.deep / 2 - 0.012;                 // the wall, right behind the desk
const FOV = 32;                                           // the lens, degrees up and down
const VIEW = { round: 0.44, down: 1.3 };                 // where the camera stands: rad round from the front, rad down from overhead
const TALL = 0.3, BROAD = 0.25;                           // what must fit in the free part of the page: the lamp, sitting and reaching
const SERVO_LAG = 0.045;                                  // s a joint is behind what it is asked for
const SERVO_DPS = 250;                                    // deg/s the servo itself can turn
const SPOT = 1.5;                                         // candela of the head's light with the whole ring lit
const smooth = (u: number) => u * u * (3 - 2 * u);
const toward = (now: number, goal: number, dt: number, lag: number) => now + (goal - now) * (1 - Math.exp(-dt / lag));

type Playing = {
  motion: Motion; id: string; phase: 'in' | 'run' | 'out'; t: number; from: Pose; took: number; cue: number; lit: number;
  settled: boolean; settle: (how: 'done' | 'stopped') => void;
};

export class LampStage {
  private canvas: HTMLCanvasElement;
  private events: StageEvents;
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(FOV, 1, 0.05, 30);
  private controls: OrbitControls;
  private sounds = new Sounds();
  private watch: ResizeObserver | null = null;
  private raf = 0;
  private last = 0;
  private idleSkips = 0;
  private clock = 0;                                  // s the stage has drawn for
  private gone = false;
  private broken = false;                             // the lamp could not be loaded: there is nothing to play a move
  private still = false;                              // the person asked for less motion: no breath while sitting
  private wide = 1;
  private high = 1;

  // The lamp
  private bones: Partial<Record<Joint, THREE.Bone>> = {};
  private rest: Partial<Record<Joint, THREE.Quaternion>> = {};
  private goal: Pose = [...HOME];                     // what the joints are asked for
  private pose: Pose = [...HOME];                     // where they are
  private playing: Playing | null = null;
  private breath = 1;                                 // how much of its breath the lamp has while it sits (0 while it plays)
  private turn = new THREE.Quaternion();
  private axis = new THREE.Vector3();

  // Its light
  private ring = new Float32Array(LEDS * 3);          // the ring now, as seen (0 to 1)
  private resting = new Float32Array(LEDS * 3);
  private moving = new Float32Array(LEDS * 3);
  private scratch = new Float32Array(LEDS * 3);
  private leds: THREE.Vector3[] = Array.from({ length: LEDS }, () => new THREE.Vector3());
  private face: THREE.Object3D | null = null;         // the middle of the shade's face, looking out of it (its +y)
  private spot: THREE.SpotLight | null = null;
  private bounce: THREE.PointLight | null = null;     // what comes back off whatever the head lights: a little, all round
  private halo: THREE.Sprite | null = null;
  private lit: THREE.MeshStandardMaterial[] = [];     // the head's own parts that the ring shines through, and how much
  private spill: number[] = [];
  private mean = new THREE.Color();
  private seen = new THREE.Vector3();
  private out = new THREE.Vector3();

  // The view
  private room: Room = { left: 0, right: 0, top: 0, bottom: 0 };
  private look = new THREE.Vector3(LAMP_AT.x + 0.2, 0.165, 0);
  private fit = 1.3;                                  // m the camera stands off for the lamp to fit what is free
  private shift = new THREE.Vector2();                // px the picture's middle is moved to the middle of what is free
  private framed = false;

  constructor(canvas: HTMLCanvasElement, events: StageEvents = {}) {
    this.canvas = canvas;
    this.events = events;
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: false, powerPreference: 'high-performance',
      ...(events.view?.hdr ? { outputBufferType: THREE.HalfFloatType } : {}) });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.12;
    this.scene.background = new THREE.Color('#080b16');
    this.scene.fog = new THREE.FogExp2('#080b16', 0.2);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.enablePan = false;
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.09;
    this.controls.rotateSpeed = 0.6;
    this.controls.zoomSpeed = 0.7;
    this.controls.minPolarAngle = 0.72;                // (never from straight overhead, never from under the desk)
    this.controls.maxPolarAngle = 1.46;
    this.controls.minAzimuthAngle = VIEW.round - 1.05;  // (round to the lamp's back on one side, to face it on the other; never
    this.controls.maxAzimuthAngle = VIEW.round + 0.8;   // from the desk's end, where there is no room behind it to see)
    this.still = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    this.controls.addEventListener('start', () => { this.transition = undefined; });
    if (events.view) this.camera.far = 40;
    if (events.view) events.view.furnish(this.scene, this.renderer, this.camera, grain(), {
      base: LAMP_AT.clone(), forward: Math.PI / 2 - LAMP_FACES, width: .18, foot: .0035,
    });
    else this.furnish();
    this.contact();
    this.size();
    this.reframe();
    if (typeof ResizeObserver !== 'undefined') {
      this.watch = new ResizeObserver(() => this.size());
      this.watch.observe(canvas);
    }
    window.addEventListener('resize', this.size);
    document.addEventListener('visibilitychange', this.shown);
    ringAt(RESTING, 0, this.ring);
    this.draw();                                       // (the room at once, before the lamp has come)
  }

  /** The lamp, brought in and stood on the desk: over when it has been drawn there. */
  async load(url = '/lamp.glb', loader = new GLTFLoader()): Promise<void> {
    if (this.face) return;                             // (it is there already)
    try {
      // Asked for up to 5 times, a second apart: one request dropped as a lamp starts must not leave the page with no lamp.
      let gltf;
      for (let tries = 1; !gltf; tries += 1) {
        try {
          gltf = await loader.loadAsync(url);
        } catch (error) {
          if (tries === 5 || this.gone) throw error;
          await new Promise((resolve) => setTimeout(resolve, 1000));
        }
      }
      if (this.gone || this.face) return;
      this.stand(gltf.scene);
      this.events.onModel?.(gltf.scene, this.camera);
      await this.renderer.compileAsync(this.scene, this.camera).catch(() => undefined);
      if (this.gone) return;
      this.reframe(true);
      this.draw();
      this.shown();                                    // (drawn from now on, while the page is in sight)
    } catch (error) {
      this.broken = true;
      this.end('stopped');
      this.playing = null;
      const message = error instanceof Error ? error.message : String(error);
      this.events.onError?.(`The lamp could not be loaded: ${message}`);
      throw error;
    }
  }

  /** A move, played: from wherever the lamp is into its first pose, through it with its light and its sounds, and back
      to standing. Over when the lamp stands at rest again ('done'), or when another move or stop() took its place
      ('stopped'). */
  play(motion: Motion, id: string): Promise<'done' | 'stopped'> {
    this.held = false;
    this.end('stopped');
    if (this.gone || this.broken) return Promise.resolve('stopped');      // (no lamp to play it: said at once, not waited for)
    return new Promise((settle) => {
      const first = motion.frames[0] || HOME;
      this.playing = { motion, id, phase: 'in', t: 0, from: [...this.goal], took: this.reach(this.goal, first, 0.22, 110), cue: 0, lit: 0, settled: false, settle };
      this.events.onPlaying?.(id);
    });
  }

  /** Back to sitting, from wherever it is. */
  stop(): void {
    this.held = false;
    const was = this.playing;
    if (!was || was.settled) return;
    this.end('stopped');
    this.playing = { ...was, phase: 'out', t: 0, from: [...this.goal], took: this.reach(this.goal, HOME, 0.35, 80), settled: true };
    this.events.onPlaying?.(null);
  }

  private held = false;
  // Only an idle simulation breathes. Live hardware poses remain exact.
  simulated = false;
  private shotName: Shot = 'hero';
  private transition?: { time: number; eye: THREE.Vector3; target: THREE.Vector3 };

  /** Follow a live target with the same servo easing used for authored moves. */
  hold(pose: Pose, ring: Float32Array) {
    if (ring.length !== this.ring.length) throw new RangeError('Expected RGB for every LED');
    if (this.playing) {
      this.end('stopped');
      this.playing = null;
      this.events.onPlaying?.(null);
    }
    this.held = true;
    this.goal = [...pose];
    this.ring.set(ring);
  }

  drawn(): Pose { return [...this.pose]; }

  setPlace(place: string) { this.events.view?.select(place); }

  /** A cue starts from the current orbit. Dragging cancels the remaining ease. */
  shot(name: Shot) {
    this.shotName = name;
    const front = this.events.view?.framing.front;
    this.controls.maxAzimuthAngle = front ? Math.PI / 2 - LAMP_FACES + .85 : VIEW.round + .8;
    this.transition = { time: performance.now(), eye: this.camera.position.clone(), target: this.controls.target.clone() };
  }

  setRoom(room: Room): void {
    this.room = { left: Math.max(0, room.left || 0), right: Math.max(0, room.right || 0), top: Math.max(0, room.top || 0), bottom: Math.max(0, room.bottom || 0) };
    if (!this.raf && !this.gone) { this.reframe(true); this.draw(); }      // (nothing moving yet: framed so at once, with no swoop when the lamp comes)
  }

  setSound(on: boolean): void { this.sounds.setOn(on); }

  dispose(): void {
    this.gone = true;
    this.end('stopped');
    cancelAnimationFrame(this.raf);
    this.watch?.disconnect();
    window.removeEventListener('resize', this.size);
    document.removeEventListener('visibilitychange', this.shown);
    this.controls.dispose();
    this.sounds.dispose();
    this.scene.traverse((one) => {
      const mesh = one as THREE.Mesh;
      mesh.geometry?.dispose?.();
      for (const material of ([] as THREE.Material[]).concat(mesh.material || [])) {
        for (const value of Object.values(material)) if (value && (value as THREE.Texture).isTexture) (value as THREE.Texture).dispose();
        material.dispose();
      }
    });
    this.spot?.shadow.map?.dispose();
    this.events.view?.dispose();
    this.renderer.dispose();
  }

  // ------------------------------------------------------------------ the move under way

  /** The move under way is over for whoever waits on it (it may still be easing back to sitting). */
  private end(how: 'done' | 'stopped') {
    const was = this.playing;
    if (!was || was.settled) return;
    was.settled = true;
    was.settle(how);
  }

  /** How long the lamp takes from one pose to another, eased: its furthest joint at `speed` deg/s, never under `least`
      (nothing, when it is there already). */
  private reach(from: Pose, to: Pose, least: number, speed: number): number {
    const far = Math.max(...from.map((value, i) => Math.abs(to[i] - value)));
    return far < 0.3 ? 0 : Math.max(least, far / speed);
  }

  /** What the joints are asked for now, and what the ring shows: the move under way, or sitting and breathing. */
  private step(dt: number) {
    this.clock += dt;
    const sitting = HOME.map((value) => value);
    if (!this.still) {
      // (a breath: the arm rises and settles a degree or so, the head a little after it)
      const air = Math.sin((this.clock / 4.6) * Math.PI * 2), after = Math.sin((this.clock / 4.6) * Math.PI * 2 - 0.9);
      sitting[3] += -0.5 * air * this.breath;
      sitting[4] += 0.9 * air * this.breath;
      sitting[0] += 0.7 * after * this.breath;
    }
    ringAt(RESTING, this.clock, this.resting);
    const now = this.playing;
    if (!now) {
      this.breath = Math.min(1, this.breath + dt / 1.2);
      this.goal = sitting;
      this.ring.set(this.resting);
      return;
    }
    this.breath = 0;
    const { motion } = now;
    const whole = seconds(motion), first = motion.frames[0] || HOME, lastPose = motion.frames[motion.frames.length - 1] || HOME;
    now.t += dt;
    let at = 0;                                        // s into the move its light is at
    if (now.phase === 'in') {
      const u = now.took > 0 ? Math.min(1, now.t / now.took) : 1;
      this.goal = now.from.map((value, i) => value + (first[i] - value) * smooth(u));
      now.lit = Math.min(1, now.lit + dt / 0.25);
      if (u >= 1) { now.phase = 'run'; now.t = 0; }
    } else if (now.phase === 'run') {
      const f = Math.min(motion.frames.length - 1, now.t * motion.fps), i = Math.min(motion.frames.length - 2, Math.floor(f));
      const a = motion.frames[Math.max(0, i)], b = motion.frames[Math.min(motion.frames.length - 1, i + 1)];
      this.goal = a.map((value, j) => value + (b[j] - value) * (f - i));
      now.lit = Math.min(1, now.lit + dt / 0.25);
      at = now.t;
      while (now.cue < motion.sounds.length && motion.sounds[now.cue].t <= now.t) {
        this.sounds.play(motion.sounds[now.cue].sound);
        now.cue += 1;
      }
      if (now.t >= whole) { now.phase = 'out'; now.t = 0; now.from = [...lastPose]; now.took = this.reach(lastPose, HOME, 0.35, 80); }
    } else {
      const u = now.took > 0 ? Math.min(1, now.t / now.took) : 1;
      this.goal = now.from.map((value, i) => value + (sitting[i] - value) * smooth(u));
      now.lit = Math.max(0, now.lit - dt / 0.5);
      at = whole + now.t;
      if (u >= 1 && now.lit <= 0) {
        this.playing = null;
        if (!now.settled) {
          now.settled = true;
          now.settle('done');
          this.events.onPlaying?.(null);
        }
      }
    }
    lightAt(motion.light, at, this.moving, this.scratch);
    for (let i = 0; i < this.ring.length; i += 1) this.ring[i] = this.resting[i] + (this.moving[i] - this.resting[i]) * now.lit;
  }

  /** The joints go after what they are asked for as servos do, and the bones are turned to where they are. */
  private move(dt: number) {
    const breath = this.simulated && !this.still && this.held && this.goal.every(v => Math.abs(v) < .01)
      ? Math.sin(performance.now() * .00125) : 0;
    const most = SERVO_DPS * dt, share = 1 - Math.exp(-dt / SERVO_LAG);
    JOINTS.forEach((joint, i) => {
      const offset = joint === 'elbow' ? .7 : joint === 'shoulder' ? -.42 : joint === 'pitch' ? .5 : 0;
      const by = (this.goal[i] + breath * offset - this.pose[i]) * share;
      this.pose[i] += Math.max(-most, Math.min(most, by));
      const bone = this.bones[joint], rest = this.rest[joint];
      if (!bone || !rest) return;
      this.axis.fromArray(BONES[joint].axis);
      bone.quaternion.copy(rest).multiply(this.turn.setFromAxisAngle(this.axis, (this.pose[i] + BONES[joint].from) * RAD));
    });
  }

  /** The ring as it is now, on the shade's face, in the head's light and in the glow round it. */
  private shine() {
    let r = 0, g = 0, b = 0, level = 0;
    for (let i = 0; i < LEDS; i += 1) {
      // (a colour as seen, to light as it is added up: a screen's 2.2)
      const lr = this.ring[i * 3] ** 2.2, lg = this.ring[i * 3 + 1] ** 2.2, lb = this.ring[i * 3 + 2] ** 2.2;
      this.leds[i].set(lr, lg, lb);
      r += lr; g += lg; b += lb;
      level += Math.max(lr, lg, lb);
    }
    level /= LEDS;
    const top = Math.max(r, g, b, 1e-6);
    this.mean.setRGB(r / top, g / top, b / top);
    if (this.spot) {
      this.spot.color.copy(this.mean);
      this.spot.intensity = SPOT * level;
    }
    if (this.bounce) {
      this.bounce.color.copy(this.mean);
      this.bounce.intensity = SPOT * 0.11 * level;
    }
    this.lit.forEach((material, i) => {
      material.emissive.copy(this.mean);
      material.emissiveIntensity = this.spill[i] * level;
    });
    if (this.halo && this.face) {
      // (the glow round the face is seen from in front of it, and not through the back of the shade)
      this.face.getWorldPosition(this.seen);
      this.out.set(0, 1, 0).transformDirection(this.face.matrixWorld);
      const facing = Math.max(0, this.out.dot(this.seen.sub(this.camera.position).normalize().negate()));
      this.halo.material.color.copy(this.mean);
      this.halo.material.opacity = Math.min(1, 0.5 * level * facing ** 1.5);
    }
  }

  // ------------------------------------------------------------------ the view

  private size = () => {
    const wide = Math.max(1, this.canvas.clientWidth), high = Math.max(1, this.canvas.clientHeight);
    const ratio = Math.min(window.devicePixelRatio || 1, this.events.view?.pixelRatio ?? 2);
    if (wide === this.wide && high === this.high && this.renderer.getPixelRatio() === ratio) return;
    this.wide = wide;
    this.high = high;
    this.renderer.setPixelRatio(ratio);
    this.renderer.setSize(wide, high, false);
    this.camera.aspect = wide / high;
    this.camera.updateProjectionMatrix();
    if (!this.raf) { this.reframe(true); this.draw(); }
  };

  /** Where the camera stands for the lamp to fit what the panels leave free, and how far the picture's middle is moved
      to the middle of that. Gone to in a moment, not at once; a person's own turn and zoom are kept through it. */
  private reframe(atOnce = false, dt = 0) {
    const free = { wide: Math.max(160, this.wide - this.room.left - this.room.right), high: Math.max(160, this.high - this.room.top - this.room.bottom) };
    const tan = Math.tan((FOV * RAD) / 2);
    const up = Math.atan((tan * free.high) / this.high), across = Math.atan((tan * free.wide) / this.high);
    const framing = this.events.view?.framing;
    const fit = Math.max((framing?.height ?? TALL) / Math.sin(up), (framing?.width ?? BROAD) / Math.sin(across));
    // (a narrow page looks at the lamp itself; a wide one at the lamp and the desk its light falls on)
    const room = Math.min(1, Math.max(0, (free.wide / free.high - 0.7) / 0.9));
    const front = framing?.front;
    const round = front ? Math.PI / 2 - LAMP_FACES : VIEW.round;
    const down = front ? Math.PI / 2 - .17 : VIEW.down - .3 * (1 - room);
    const lookX = front ? LAMP_AT.x : LAMP_AT.x + 0.03 + (framing?.offset ?? 0.2) * room;
    const shiftX = (this.room.right - this.room.left) / 2;
    const shiftY = (this.room.bottom - this.room.top) / 2 + (this.shotName === 'visit' ? free.high * 0.065 : 0);
    const first = atOnce || !this.framed || (!!this.events.view && this.still);
    const was = this.fit;
    this.fit = first ? fit : toward(this.fit, fit, dt, 0.16);
    this.shift.set(first ? shiftX : toward(this.shift.x, shiftX, dt, 0.16), first ? shiftY : toward(this.shift.y, shiftY, dt, 0.16));
    if (framing) this.look.y = framing.centerY;
    this.look.z = front ? LAMP_AT.z : 0;
    this.look.x = first ? lookX : toward(this.look.x, lookX, dt, 0.16);
    const shot = this.shotName === 'hero' ? null : SHOTS[this.shotName];
    // The authored shot assumes a clear landscape viewport. Keep its eye and
    // target, widening the lens to fit a phone, drawer or open film strip.
    const zoom = shot ? Math.min(1, free.wide / (1.45 * this.high), free.high / this.high) : 1;
    const nextZoom = first || this.still ? zoom : toward(this.camera.zoom, zoom, dt, 0.16);
    if (Math.abs(nextZoom - this.camera.zoom) > 0.00001) {
      this.camera.zoom = nextZoom;
      this.camera.updateProjectionMatrix();
    }
    const cue = this.transition;
    if (shot || cue) {
      this.controls.minDistance = 0.2;
      this.controls.maxDistance = Math.max(6, this.fit * 1.9);
      if (cue) {
        const at = shot ? new THREE.Vector3(...shot.target) : this.look;
        const eye = shot ? new THREE.Vector3(...shot.eye)
          : new THREE.Vector3().setFromSphericalCoords(this.fit, down, round).add(at);
        const t = this.still ? 1 : Math.min(1, (performance.now() - cue.time) / 900);
        const eased = t * t * (3 - 2 * t);
        this.camera.position.lerpVectors(cue.eye, eye, eased);
        this.controls.target.lerpVectors(cue.target, at, eased);
        if (t === 1) this.transition = undefined;
      }
    } else {
      this.controls.target.copy(this.look);
      this.controls.minDistance = this.fit * 0.5;
      this.controls.maxDistance = this.fit * 1.9;
      if (!this.framed) {
        // (a narrow page looks from higher, as a phone held over a desk does: the desk fills its foot, not the dark under it)
        this.camera.position.setFromSphericalCoords(this.fit, down, round).add(this.look);
        this.framed = true;
      } else if (Math.abs(this.fit - was) > 1e-6) {
        // (as near or as far as the person had it, of what fits now)
        this.camera.position.sub(this.controls.target).multiplyScalar(this.fit / was).add(this.controls.target);
      }
    }
    if (Math.abs(this.shift.x) > 0.25 || Math.abs(this.shift.y) > 0.25) this.camera.setViewOffset(this.wide, this.high, this.shift.x, this.shift.y, this.wide, this.high);
    else if (this.camera.view?.enabled) this.camera.clearViewOffset();
  }

  private shown = () => {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.idleSkips = 0;
    if (document.hidden || this.gone) return;
    this.last = performance.now();
    this.raf = requestAnimationFrame(this.tick);
  };

  private tick = (now: number) => {
    if (this.gone) return;
    this.raf = requestAnimationFrame(this.tick);
    if (this.events.view) {
      if (this.renderer.getPixelRatio() !== Math.min(window.devicePixelRatio || 1, this.events.view.pixelRatio)) this.size();
      const atRest = !this.held || this.pose.every((angle, i) => Math.abs(angle - this.goal[i]) < 0.01);
      if (atRest && !this.playing && !this.transition && !this.events.view.busy && now - this.last < 32) {
        this.idleSkips++;
        return;
      }
    }
    // (the time that has really passed, so that a move lasts what it lasts on a computer that draws slowly too: at five
    // pictures a second a nod is still three seconds, drawn in fewer poses. A quarter of a second at most, for a page that
    // stood still a while; the servo's lag and the camera's ease are exact for any step.)
    const dt = Math.min(0.25, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    if (!this.held) this.step(dt);
    this.move(dt);
    this.reframe(false, dt);
    this.draw();
  };

  private draw() {
    this.controls.update();
    this.shine();
    if (this.events.view) this.events.view.render(this.renderer, this.scene, this.camera, this.idleSkips);
    else this.renderer.render(this.scene, this.camera);
    this.idleSkips = 0;
  }

  // ------------------------------------------------------------------ the room and the lamp in it

  /** The room: a desk, the wall behind it, the floor, two quiet things on the desk, and the little light a night has. */
  private furnish() {
    const wood = new THREE.MeshStandardMaterial({ map: grain(), color: '#8a6a52', roughness: 0.62, metalness: 0 });
    const top = new THREE.Mesh(new THREE.BoxGeometry(DESK.wide, DESK.thick, DESK.deep), wood);
    top.position.set(0, -DESK.thick / 2, 0);
    top.receiveShadow = true;
    this.scene.add(top);
    const dark = new THREE.MeshStandardMaterial({ color: '#1b2036', roughness: 0.8 });
    for (const side of [-1, 1]) {
      const leg = new THREE.Mesh(new THREE.BoxGeometry(0.04, DESK.high - DESK.thick, DESK.deep - 0.1), dark);
      leg.position.set(side * (DESK.wide / 2 - 0.06), -DESK.thick - (DESK.high - DESK.thick) / 2, 0);
      leg.receiveShadow = true;
      this.scene.add(leg);
    }
    // (the wall has a little of the night's own blue even where no light reaches it: the page's ground, not a black hole)
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(9, 4.4), new THREE.MeshStandardMaterial({ color: '#2b3668', roughness: 0.96, emissive: '#0d1326', emissiveIntensity: 1 }));
    wall.position.set(0, 1.2, WALL_Z);
    wall.receiveShadow = true;
    this.scene.add(wall);
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(9, 6), new THREE.MeshStandardMaterial({ color: '#0d1122', roughness: 0.9 }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.set(0, -DESK.high, 1.6);
    floor.receiveShadow = true;
    this.scene.add(floor);

    // A notebook, closed, where the lamp's light falls; and a cup further along
    const book = new THREE.Group();
    const cover = new THREE.Mesh(new THREE.BoxGeometry(0.2, 0.014, 0.145), new THREE.MeshStandardMaterial({ color: '#27408f', roughness: 0.55 }));
    const pages = new THREE.Mesh(new THREE.BoxGeometry(0.194, 0.01, 0.141), new THREE.MeshStandardMaterial({ color: '#e9e4d8', roughness: 0.9 }));
    cover.position.y = 0.007;
    pages.position.set(0.002, 0.0072, 0.003);
    book.add(cover, pages);
    book.position.set(0.05, 0, 0.1);
    book.rotation.y = -0.22;
    const clay = new THREE.MeshStandardMaterial({ color: '#ded8cc', roughness: 0.42, side: THREE.DoubleSide });
    const cup = new THREE.Group();
    const side = new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.035, 0.088, 40, 1, true), clay);
    const foot = new THREE.Mesh(new THREE.CircleGeometry(0.035, 40), clay);
    const drink = new THREE.Mesh(new THREE.CircleGeometry(0.038, 40), new THREE.MeshStandardMaterial({ color: '#2a1a12', roughness: 0.25 }));
    const ear = new THREE.Mesh(new THREE.TorusGeometry(0.024, 0.006, 12, 28, Math.PI), clay);
    side.position.y = 0.044;
    foot.rotation.x = Math.PI / 2;
    foot.position.y = 0.0005;
    drink.rotation.x = -Math.PI / 2;
    drink.position.y = 0.07;
    ear.rotation.z = -Math.PI / 2;
    ear.position.set(0.04, 0.046, 0);
    cup.add(side, foot, drink, ear);
    cup.position.set(0.47, 0, -0.14);
    cup.rotation.y = 0.5;
    for (const thing of [book, cup]) {
      thing.traverse((one) => { one.castShadow = true; one.receiveShadow = true; });
      this.scene.add(thing);
    }

    // The night's own light: enough to see the lamp by when its ring is dark, cool, from above and from behind
    this.scene.add(new THREE.HemisphereLight('#b4bde0', '#14121c', 0.5));
    const moon = new THREE.DirectionalLight('#c3ccff', 0.55);
    moon.position.set(-1.6, 2.2, 0.5);
    this.scene.add(moon);
    const front = new THREE.DirectionalLight('#d9dcee', 0.24);
    front.position.set(0.9, 0.8, 2);
    this.scene.add(front);
  }

  private contact() {
    // Under the lamp's base, the dark a thing standing on a desk has under it (the head's light never reaches there)
    const under = new THREE.Mesh(new THREE.PlaneGeometry(0.3, 0.3), new THREE.MeshBasicMaterial({ map: bloom(), color: '#000000', transparent: true, opacity: 0.62, depthWrite: false,
      polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }));
    under.rotation.x = -Math.PI / 2;
    under.position.set(LAMP_AT.x, 0.0008, LAMP_AT.z);
    under.renderOrder = 1;
    this.scene.add(under);
  }

  /** The lamp, stood on the desk: turned to face along it, its bones found, its face given its ring and its light. */
  private stand(lamp: THREE.Object3D) {
    for (const joint of JOINTS) {
      const bone = lamp.getObjectByName(BONES[joint].bone) as THREE.Bone | undefined;
      if (!bone) throw new Error(`the model has no bone called ${BONES[joint].bone}`);
      this.bones[joint] = bone;
      this.rest[joint] = bone.quaternion.clone();
    }
    lamp.traverse((one) => {
      const mesh = one as THREE.Mesh;
      if (!mesh.isMesh) return;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.frustumCulled = false;                      // (a skinned part is measured where it was drawn, not where its bone has taken it)
    });
    // The shade's face: the diffuser (the head's part in the material "Level 6"), measured in the head bone's own frame
    // as the model was drawn. Where its middle is, which way it looks and how wide it is are taken from the part itself
    // (the bone lies near the shade's axis, and not on it).
    if (this.events.view) lamp.traverse(one => {
      if (!(one instanceof THREE.Mesh)) return;
      const mat = one.material;
      if (mat instanceof THREE.MeshStandardMaterial) {
        const brightness = Math.max(mat.color.r, mat.color.g, mat.color.b);
        mat.roughness = brightness > 0.6 ? 0.42 : brightness < 0.05 ? 0.6 : 0.38;
        mat.metalness = 0;
      }
    });
    lamp.updateMatrixWorld(true);
    const head = this.bones.roll!;
    const measured: number[] = [];
    const at = new THREE.Vector3();
    lamp.traverse((one) => {
      const mesh = one as THREE.Mesh;
      if (!mesh.isMesh || !within(mesh, '5_wrist_pitch')) return;
      const material = mesh.material as THREE.MeshStandardMaterial;
      if (material.name === 'Level 6') {
        const points = mesh.geometry.getAttribute('position');
        for (let i = 0; i < points.count; i += 1) {
          mesh.getVertexPosition(i, at);
          head.worldToLocal(mesh.localToWorld(at));
          measured.push(at.x, at.y, at.z);
        }
        // (its own copy of the material: the base has parts in the same one, which must never glow)
        const own = material.clone();
        mesh.material = own;
        this.lit.push(own);
        this.spill.push(0.06);
      } else if (material.name === 'Level 1') {
        const own = material.clone();
        mesh.material = own;
        this.lit.push(own);
        this.spill.push(0.06);                         // (the shade's shell, lit a little from within)
      }
    });
    // (not found: where the first lamp software's simulator had it, 72 mm along the bone and 83 mm across)
    const found = flat(measured) || { middle: new THREE.Vector3(0, 0.068, 0), out: new THREE.Vector3(0, 1, 0), front: 0.004, across: 0.083 };
    const across = found.across;
    const face = new THREE.Object3D();
    face.position.copy(found.middle).addScaledVector(found.out, found.front);
    face.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), found.out);
    head.add(face);
    this.face = face;

    // Which way the lamp faces: out of its shade, as the model was drawn. Turned to look along the desk, and stood on it.
    lamp.updateMatrixWorld(true);
    const out = new THREE.Vector3(0, 1, 0).transformDirection(face.matrixWorld);
    lamp.rotation.y = Math.atan2(out.z, out.x) - LAMP_FACES;      // (turning by a takes a from a heading measured from x towards z)
    lamp.updateMatrixWorld(true);
    const base = lamp.getObjectByName('0_base') || lamp;
    const box = new THREE.Box3().setFromObject(base);
    const middle = box.getCenter(new THREE.Vector3());
    lamp.position.set(LAMP_AT.x - middle.x, -box.min.y, LAMP_AT.z - middle.z);
    lamp.updateMatrixWorld(true);
    this.scene.add(lamp);

    // The ring on the face: 32 lights behind a diffuser, each its own colour, run into its neighbours
    const glow = new THREE.ShaderMaterial({
      uniforms: { leds: { value: this.leds }, across: { value: across } },
      vertexShader: 'varying vec2 at; void main() { at = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
      fragmentShader: `
        uniform vec3 leds[${LEDS}];
        uniform float across;
        varying vec2 at;
        void main() {
          float r = length(at) / across;
          float round = (atan(at.x, at.y) / 6.28318530718 + 1.0) * ${LEDS}.0;
          int a = int(mod(floor(round), ${LEDS}.0));
          int b = int(mod(floor(round) + 1.0, ${LEDS}.0));
          float u = fract(round);
          vec3 colour = mix(leds[a], leds[b], u * u * (3.0 - 2.0 * u));
          // (each light a little brighter over itself than between two; a bright band where the ring is, a wash over the rest)
          float bead = 0.9 + 0.1 * cos((u - 0.5) * 6.28318530718);
          float band = exp(-pow((r - 0.68) / 0.18, 2.0));
          float wash = smoothstep(1.0, 0.86, r) * smoothstep(0.14, 0.6, r);
          // (a light's own colour stays its colour: it is not passed through the picture's tone curve, which whitens what
          // is bright, and where it is lit it is seen in place of the pale part under it, not added to it)
          vec3 lit = colour * (band * bead * 1.3 + wash * 0.5);
          gl_FragColor = vec4(lit * ${this.events.view?.hdr ? '3.0' : '1.0'}, clamp(max(lit.r, max(lit.g, lit.b)) * 1.15, 0.0, 1.0));
          #include <colorspace_fragment>
        }`,
      transparent: true, premultipliedAlpha: true, depthWrite: false, side: THREE.DoubleSide, toneMapped: false,
    });
    const disc = new THREE.Mesh(new THREE.RingGeometry(across * 0.14, across, 96, 1), glow);
    disc.rotation.x = -Math.PI / 2;                    // (drawn facing z, laid to face out of the shade, the bone's y)
    disc.position.y = 0.0012;
    disc.renderOrder = 2;
    face.add(disc);

    // The head's light: where the face looks, as wide as a ring behind a diffuser throws it, with the desk's shadows
    const spot = new THREE.SpotLight('#ffffff', 0, 4.5, 1.02, 0.85, 2);
    spot.position.set(0, 0.014, 0);
    const aim = new THREE.Object3D();
    aim.position.set(0, 1, 0);
    face.add(spot, aim);
    spot.target = aim;
    spot.castShadow = true;
    spot.shadow.mapSize.setScalar(2048);
    spot.shadow.camera.near = 0.03;
    spot.shadow.camera.far = 4.5;
    spot.shadow.bias = -0.0006;
    spot.shadow.normalBias = 0.004;
    spot.shadow.radius = 3.5;
    this.spot = spot;
    const bounce = new THREE.PointLight('#ffffff', 0, 3, 2);
    bounce.position.set(0, 0.3, 0);
    face.add(bounce);
    this.bounce = bounce;

    // The glow round the face, as a bright thing has in a dark room
    const halo = new THREE.Sprite(new THREE.SpriteMaterial({ map: bloom(), color: '#ffffff', transparent: true, opacity: 0, blending: THREE.AdditiveBlending, depthWrite: false }));
    halo.scale.setScalar(0.46);
    halo.position.set(0, 0.012, 0);
    halo.renderOrder = 3;
    face.add(halo);
    this.halo = halo;

    this.move(0);                                      // (in the pose it is in already: a move asked for before it came goes on)
    lamp.updateMatrixWorld(true);
  }
}

/** The flat round part these points are of (x, y, z each): its middle, the way it faces (away from where it is measured
    from), how far its front is from its middle and how wide it is from its axis. None, for too few points. */
function flat(points: number[]): { middle: THREE.Vector3; out: THREE.Vector3; front: number; across: number } | null {
  const count = points.length / 3;
  if (count < 12) return null;
  const middle = new THREE.Vector3();
  for (let i = 0; i < points.length; i += 3) {
    middle.x += points[i];
    middle.y += points[i + 1];
    middle.z += points[i + 2];
  }
  middle.divideScalar(count);
  // How the points are spread: they lie widest along two ways, which are in the part's plane, and it faces across both
  const spread = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
  for (let i = 0; i < points.length; i += 3) {
    const d = [points[i] - middle.x, points[i + 1] - middle.y, points[i + 2] - middle.z];
    for (let a = 0; a < 3; a += 1) for (let b = 0; b < 3; b += 1) spread[a][b] += d[a] * d[b];
  }
  const times = (m: number[][], v: number[]) => m.map((row) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
  const widest = (m: number[][], from: number[]) => {
    let v = from;
    for (let k = 0; k < 80; k += 1) {
      const w = times(m, v), long = Math.hypot(w[0], w[1], w[2]) || 1;
      v = w.map((c) => c / long);
    }
    return v;
  };
  const first = widest(spread, [0.31, 0.57, 0.76]);
  const much = times(spread, first).reduce((sum, c, i) => sum + c * first[i], 0);
  const second = widest(spread.map((row, a) => row.map((c, b) => c - much * first[a] * first[b])), [0.73, -0.21, 0.65]);
  const out = new THREE.Vector3().fromArray(first).cross(new THREE.Vector3().fromArray(second)).normalize();
  if (!(out.lengthSq() > 0.5)) return null;
  if (out.dot(middle) < 0) out.negate();
  let front = 0, across = 0;
  const d = new THREE.Vector3();
  for (let i = 0; i < points.length; i += 3) {
    d.set(points[i], points[i + 1], points[i + 2]).sub(middle);
    const along = d.dot(out);
    front = Math.max(front, along);
    across = Math.max(across, d.addScaledVector(out, -along).length());
  }
  return across > 0.02 ? { middle, out, front, across } : null;
}

/** Whether a part of the model is under the node of this name. */
function within(one: THREE.Object3D, name: string): boolean {
  for (let at: THREE.Object3D | null = one; at; at = at.parent) if (at.name === name) return true;
  return false;
}

/** The desk's wood: a warm brown with its grain along the desk, drawn once. */
function grain(): THREE.Texture {
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = 512;
  const pen = canvas.getContext('2d');
  if (pen) {
    pen.fillStyle = '#c9a88a';
    pen.fillRect(0, 0, canvas.width, canvas.height);
    let seed = 91;
    const next = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    for (let i = 0; i < 520; i += 1) {
      const y = next() * canvas.height, high = 0.6 + next() * 2.6, shade = next();
      pen.fillStyle = shade > 0.5 ? `rgba(255, 236, 214, ${0.03 + next() * 0.07})` : `rgba(74, 44, 24, ${0.03 + next() * 0.09})`;
      pen.fillRect(0, y, canvas.width, high);
    }
    for (let i = 0; i < 26; i += 1) {                  // (a few longer, darker lines of grain)
      pen.strokeStyle = `rgba(66, 38, 20, ${0.06 + next() * 0.08})`;
      pen.lineWidth = 0.8 + next() * 1.4;
      const y = next() * canvas.height, bend = (next() - 0.5) * 18;
      pen.beginPath();
      pen.moveTo(0, y);
      pen.bezierCurveTo(canvas.width * 0.3, y + bend, canvas.width * 0.7, y - bend, canvas.width, y + bend * 0.4);
      pen.stroke();
    }
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 8;
  return texture;
}

/** A soft round glow, bright in the middle and gone at its edge. */
function bloom(): THREE.Texture {
  const canvas = document.createElement('canvas');
  canvas.width = 128;
  canvas.height = 128;
  const pen = canvas.getContext('2d');
  if (pen) {
    const fade = pen.createRadialGradient(64, 64, 0, 64, 64, 64);
    fade.addColorStop(0, 'rgba(255, 255, 255, 0.9)');
    fade.addColorStop(0.22, 'rgba(255, 255, 255, 0.42)');
    fade.addColorStop(0.55, 'rgba(255, 255, 255, 0.1)');
    fade.addColorStop(1, 'rgba(255, 255, 255, 0)');
    pen.fillStyle = fade;
    pen.fillRect(0, 0, 128, 128);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}
