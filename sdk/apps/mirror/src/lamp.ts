// The 3D lamp in Mirror: lamp-school's own stage (sdk/apps/lamp-school/src/lamp/stage.ts), with its model, its bones,
// its ring and its room, posed live from the lamp's bus. There is one lamp model: Mirror imports the stage, the body
// (body.ts) and the ring (led.ts) by path and copies none of them.
//
// The stage plays moves and has no call that holds a pose given from outside. So Mirror replaces the stage's own
// step (what the joints are asked for and what the ring shows, once a frame) on its one instance: the joints are asked
// for where the lamp says they are, and the ring shows what the lamp says it shows. The rest is the stage's own: the
// joints following as servos do (`move`), the ring's light on the desk (`shine`), the view. stage-test.ts reaches inside
// the stage the same way; if lamp-school renames what this uses, Mirror says so at once rather than drawing a still lamp.
//
// What it reads (crates/msgs/src/lib.rs):
//   body/joint_states   lamp_msgs/JointState: `name` [base_yaw, shoulder, elbow, head_roll, head_pitch] and `position`,
//                       each in radians from its servo's middle (count 2048), growing with its counts
//                       (crates/body/src/bus_out.rs `radians`)
//   body/limits         lamp_msgs/BodyLimits: each joint's `stand` in counts, on a lamp that stands
//   light/state         lamp_msgs/Light: `on`, `colour` (one of ten names) and `level` (1 to 5)

import { CanvasTexture, Mesh, MeshBasicMaterial, PlaneGeometry, SRGBColorSpace, type Scene } from 'three';
import { LampStage } from '../../lamp-school/src/lamp/stage.ts';
import { HOME, JOINTS, STAND, fromCounts, type Joint, type Pose } from '../../lamp-school/src/lamp/body.ts';
import { LEDS } from '../../lamp-school/src/lamp/led.ts';

/** Each of lamp-school's joints by its name on the bus. */
const BUS_NAME: Record<Joint, string> = { pitch: 'head_pitch', roll: 'head_roll', yaw: 'base_yaw', shoulder: 'shoulder', elbow: 'elbow' };
const COUNTS_A_RADIAN = 4096 / (2 * Math.PI);
const MIDDLE = 2048;

/** Each colour as the ring drives it, each channel a share of its brightest: crates/msgs Light::TINTS. */
export const TINTS: Record<string, [number, number, number]> = {
  yellow: [1.0, 0.8, 0.0], red: [1.0, 0.0, 0.0], green: [0.0, 1.0, 0.12], blue: [0.0, 0.22, 1.0], cyan: [0.0, 0.9, 1.0],
  purple: [0.62, 0.0, 1.0], orange: [1.0, 0.34, 0.0], pink: [1.0, 0.22, 0.42], white: [1.0, 0.88, 0.72], warm: [1.0, 0.55, 0.0],
};
const BRIGHTEST = 5;

export type JointStateMessage = { name?: unknown; position?: unknown };
export type LimitsMessage = { joints?: { name?: unknown; stand?: unknown }[] };
export type LightMessage = { on?: unknown; colour?: unknown; level?: unknown };

/** Where the joints are, as lamp-school's pose (degrees from standing, in body.ts JOINTS' order, its signs: the head's
    pitch up-positive, which is fewer counts), from a body/joint_states message, measured from `stand` (counts, in the
    same order). A joint the message does not carry is null. */
export function poseOf(message: JointStateMessage, stand: readonly number[] = STAND): (number | null)[] {
  const names = Array.isArray(message.name) ? message.name : [];
  const positions = Array.isArray(message.position) ? message.position : [];
  const counts = JOINTS.map((joint) => {
    const at = names.indexOf(BUS_NAME[joint]);
    const radians = at >= 0 ? positions[at] : undefined;
    return typeof radians === 'number' && Number.isFinite(radians) ? MIDDLE + radians * COUNTS_A_RADIAN : null;
  });
  const pose = fromCounts(counts.map((count, i) => (count === null ? 0 : count - stand[i])));
  return pose.map((degrees, i) => (counts[i] === null ? null : degrees));
}

/** The ring's 32 lights as the stage takes them (each r, g, b from 0 to 1, as a colour is seen on a screen) for a
    light/state message. The ring drives its LEDs in shares of their brightest, which is light, and the stage turns a
    seen colour into light by a power of 2.2: so a channel is seen at its share to the power of 1 / 2.2. A level of 1
    is a quarter of the brightest; off is dark. */
export function ringOf(message: LightMessage, out: Float32Array): void {
  const tint = TINTS[String(message.colour)] ?? TINTS.warm;
  const level = Math.min(BRIGHTEST, Math.max(1, Number(message.level) || BRIGHTEST));
  const share = message.on === false ? 0 : 0.25 + (0.75 * (level - 1)) / (BRIGHTEST - 1);
  const seen = tint.map((channel) => (channel * share) ** (1 / 2.2));
  for (let i = 0; i < LEDS; i += 1) out.set(seen, i * 3);
}

/** What Mirror uses inside lamp-school's stage. */
type Inside = { step: (dt: number) => void; goal: Pose; pose: Pose; ring: Float32Array; sounds?: { dispose?: () => void } };

export class LiveLamp {
  readonly stage: LampStage;
  /** Whether the joints said where they are within the last second (a body that stopped is not read as the lamp). */
  joined = false;
  private inside: Inside;
  private asked: Pose = [...HOME];
  private ring = new Float32Array(LEDS * 3);
  private stand: number[] = [...STAND];
  private heard = 0;
  private screen: Mesh<PlaneGeometry, MeshBasicMaterial> | null = null;

  constructor(canvas: HTMLCanvasElement, onError: (message: string) => void) {
    this.stage = new LampStage(canvas, { onError });
    const inside = this.stage as unknown as Partial<Inside>;
    if (typeof inside.step !== 'function' || !Array.isArray(inside.goal) || !Array.isArray(inside.pose) || !(inside.ring instanceof Float32Array)) {
      throw new Error("lamp-school's stage has changed: Mirror poses it through its step, goal, pose and ring");
    }
    this.inside = inside as Inside;
    // (Mirror plays no move, so the stage's small sounds are let go: it keeps no sound device open)
    this.inside.sounds?.dispose?.();
    this.stage.setSound(false);
    ringOf({ on: true, colour: 'warm', level: 3 }, this.ring);
    this.inside.step = () => {
      this.inside.goal = [...this.asked];
      this.inside.ring.set(this.ring);
    };
  }

  /** The lamp's model, brought in: over when it is drawn. */
  load(url: string): Promise<void> {
    return this.stage.load(url);
  }

  joints(message: JointStateMessage): void {
    const pose = poseOf(message, this.stand);
    this.asked = this.asked.map((was, i) => pose[i] ?? was);
    this.heard = performance.now();
    this.joined = true;
  }

  /** The lamp's own stood arm, from body/limits: the shoulder and the elbow are measured from it, where it says it. */
  limits(message: LimitsMessage): void {
    for (const joint of Array.isArray(message.joints) ? message.joints : []) {
      const i = JOINTS.findIndex((one) => BUS_NAME[one] === joint?.name);
      if ((JOINTS[i] === 'shoulder' || JOINTS[i] === 'elbow') && typeof joint.stand === 'number' && joint.stand > 0 && joint.stand < 4096) this.stand[i] = joint.stand;
    }
  }

  light(message: LightMessage): void {
    ringOf(message, this.ring);
  }

  /** A picture on the room's wall behind the lamp (the webcam's, on pai sim), drawn again each call; null takes it down. */
  wall(picture: HTMLCanvasElement | null): void {
    const scene = (this.stage as unknown as { scene: Scene }).scene;
    if (this.screen && (!picture || this.screen.material.map?.image !== picture)) {
      scene.remove(this.screen);
      this.screen.geometry.dispose();
      this.screen.material.map?.dispose();
      this.screen.material.dispose();
      this.screen = null;
    }
    if (!picture) return;
    if (!this.screen) {
      const map = new CanvasTexture(picture);
      map.colorSpace = SRGBColorSpace;
      const wide = 0.42;
      this.screen = new Mesh(new PlaneGeometry(wide, (wide * picture.height) / picture.width), new MeshBasicMaterial({ map, fog: false }));
      this.screen.name = 'webcam-wall';
      this.screen.position.set(-0.15, 0.25, -0.389); // just off lamp-school's wall (WALL_Z)
      scene.add(this.screen);
    }
    this.screen.material.map!.needsUpdate = true;
  }

  /** Seconds since the joints last said where they are; Infinity before they ever did. */
  age(): number {
    const age = this.heard ? (performance.now() - this.heard) / 1000 : Infinity;
    this.joined = age < 1;
    return age;
  }

  /** The pose the joints were last said to be in. */
  said(): Pose { return [...this.asked]; }
  /** The ring's first light as the stage draws it now: red, green and blue, 0 to 1, as seen. */
  ringNow(): number[] { return Array.from(this.inside.ring.slice(0, 3)); }
  /** The pose the drawn lamp is in now (the stage's joints follow what was said as servos do). */
  drawn(): Pose { return [...this.inside.pose]; }
}
