// The lamp's body, as lampOS has it: its five joints and what they may do. Everything here is the lamp's own, read from
// lampOS and kept in its units, so that a move made on this page is a move the real lamp plays:
//   the joints, their names and their order      hal/recordings/*.csv's columns
//   what each may be asked to go to              robots/lamp/SAFETY.md, motion.joint_limits
//   how fast a joint may turn                    SAFETY.md motion.max_speed (120 deg/s), under the servo's own 250
//   how far the body may lean off its base       SAFETY.md motion.max_cog_offset_mm (22 mm), scored on robots/lamp/urdf/lamp.urdf
//   the checks themselves                        hal/drivers/motors/recording_stability.py and recording_timing.py
// A joint's number is HAL's: degrees, with HAL's sign. Nothing here draws or plays; the page and the server both use it.

export const JOINTS = ['base_yaw', 'base_pitch', 'elbow_pitch', 'wrist_pitch', 'wrist_roll'] as const;
export type Joint = (typeof JOINTS)[number];
/** A pose: the five joints' angles, in JOINTS' order. */
export type Pose = number[];

/** What each joint may be asked to go to (SAFETY.md: every goal is clamped into it, whoever asked). */
export const LIMITS: Record<Joint, readonly [number, number]> = {
  base_yaw: [-105, 105],
  base_pitch: [-2, 67],
  elbow_pitch: [-11, 77],
  wrist_pitch: [-89, 57],
  wrist_roll: [-60, 60],
};
/** Where the lamp's own recordings begin and end: it sits like this between moves. */
export const HOME: Pose = [-2.4, 29.8, 27.1, -26.3, 8.2];
/** The pose the 3D model was drawn in (hal/presets.py AIM_CENTER): a joint is turned by how far it is from this. */
export const CENTER: Pose = [0, 25, 43, 30, 10];
/** The ways the lamp is aimed by name (hal/presets.py AIM_PRESETS), for whoever writes a move to know its signs by. */
export const AIMS: Record<string, Pose> = {
  center: [0, 25, 43, 30, 10],
  desk: [0.6, 41, 42.9, 29.8, 9.2],
  wall: [0.6, 19, 42.9, -6, 0],
  left: [-91.57, 2.62, 35.5, 52.07, 10.06],
  right: [88.36, 2.62, 35.5, 52.07, 10.06],
  up: [-0.4, 39, 65, 27.9, 8.9],
  down: [0, 8, 15, -8, 5],
  user: [0, 26, 33, -38, 10],
};
export const MAX_SPEED = 120;          // deg/s a joint may be asked for: a faster move is stretched in time, never refused
export const SERVO_MAX_DPS = 250;      // deg/s the servo itself can turn
export const MAX_COG_MM = 22;          // mm the centre of gravity may sit off the base's axis: a move past it is refused
export const FPS = 30;                 // frames a second a move is played at

type Link = { joint: Joint; offset: number[]; rpy: number[]; axis: number[]; mass: number };
// robots/lamp/urdf/lamp.urdf, its one chain from the base up: each joint's place on its parent, its axis, and the mass
// of the link it carries (which the URDF puts at that link's own origin: estimates, good for ranking poses by how far
// they throw the centre of gravity, and for nothing else).
const CHAIN: Link[] = [
  { joint: 'base_yaw', offset: [0, 0, 0.0495], rpy: [0, 0, 0], axis: [0, 0, -1], mass: 0.12 },
  { joint: 'base_pitch', offset: [0, 0, 0.0471], rpy: [0, -0.520108, 0], axis: [0, 1, 0], mass: 0.1 },
  { joint: 'elbow_pitch', offset: [-0.0948, 0, 0.0986], rpy: [0, 0.472984, 0], axis: [0, -1, 0], mass: 0.14 },
  { joint: 'wrist_pitch', offset: [0.0706, 0, 0.0684], rpy: [0, 0.459022, 0], axis: [0, 1, 0], mass: 0.05 },
  { joint: 'wrist_roll', offset: [0.0377, 0, 0.0415], rpy: [0.0960535, -0.00508842, 0.10577], axis: [-0.672406, 0, -0.740182], mass: 0.18 },
];
const ROOT_MASS = 0.9;

type M3 = number[][];
const mul = (a: M3, b: M3): M3 => a.map((row) => [0, 1, 2].map((j) => row[0] * b[0][j] + row[1] * b[1][j] + row[2] * b[2][j]));
const apply = (m: M3, v: number[]): number[] => m.map((row) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
const rpy = (r: number, p: number, y: number): M3 => {
  const cr = Math.cos(r), sr = Math.sin(r), cp = Math.cos(p), sp = Math.sin(p), cy = Math.cos(y), sy = Math.sin(y);
  return [
    [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
    [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
    [-sp, cp * sr, cp * cr],
  ];
};
const about = (axis: number[], angle: number): M3 => {
  const n = Math.hypot(axis[0], axis[1], axis[2]);
  const x = axis[0] / n, y = axis[1] / n, z = axis[2] / n;
  const s = Math.sin(angle), c = Math.cos(angle), t = 1 - c;
  return [
    [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
    [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
    [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
  ];
};
const RAD = Math.PI / 180;

/** Where each joint is, in metres from the middle of the base's foot (x forward, y to the lamp's left, z up), and where
    the head is (the last). With `turned` false the base's own turn is left out, as the tip-over check leaves it. */
export function joints(pose: Pose, turned = true): number[][] {
  let rot: M3 = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
  let at = [0, 0, 0];
  const out: number[][] = [];
  CHAIN.forEach((link, i) => {
    const step = apply(rot, link.offset);
    at = [at[0] + step[0], at[1] + step[1], at[2] + step[2]];
    out.push(at);
    const angle = !turned && link.joint === 'base_yaw' ? 0 : pose[i] || 0;
    rot = mul(mul(rot, rpy(link.rpy[0], link.rpy[1], link.rpy[2])), about(link.axis, angle * RAD));
  });
  return out;
}

/** The whole body's centre of gravity over the desk, in mm from the base's axis (recording_stability.py cog_xy_mm). */
export function cogXY(pose: Pose): [number, number] {
  const places = joints(pose);
  let total = ROOT_MASS, mx = 0, my = 0;
  CHAIN.forEach((link, i) => {
    total += link.mass;
    mx += link.mass * places[i][0];
    my += link.mass * places[i][1];
  });
  return [(mx / total) * 1000, (my / total) * 1000];
}
/** How far the centre of gravity is off the base's axis, in mm: the number the lamp refuses a recording by. */
export const cogOffset = (pose: Pose): number => Math.hypot(...cogXY(pose));

/** The frame of a move that leans furthest, and by how much (recording_stability.py worst_frame). */
export function worstFrame(frames: Pose[]): { index: number; mm: number } {
  let index = -1, mm = 0;
  frames.forEach((frame, i) => {
    const offset = cogOffset(frame);
    if (offset > mm) { index = i; mm = offset; }
  });
  return { index, mm };
}

/** A pose with every joint inside what it may be asked for. */
export const clamped = (pose: Pose): Pose => pose.map((value, i) => Math.min(LIMITS[JOINTS[i]][1], Math.max(LIMITS[JOINTS[i]][0], value)));

/** The fastest any joint turns between two frames `dt` apart, in deg/s. */
export const speedBetween = (a: Pose, b: Pose, dt: number): number => Math.max(...a.map((value, i) => Math.abs(b[i] - value))) / Math.max(dt, 1e-3);

/** A move's times with every gap wide enough for its fastest joint (recording_timing.py stretch_timeline): the lamp
    slows what asks for more than it may turn, and never drops or changes a pose. */
export function stretched(times: number[], frames: Pose[], maxDps = MAX_SPEED): number[] {
  const out = [times[0]];
  for (let i = 1; i < frames.length; i += 1) {
    const authored = Math.max(times[i] - times[i - 1], 1e-3);
    const peak = Math.max(...frames[i].map((value, j) => Math.abs(value - frames[i - 1][j])));
    out.push(out[i - 1] + Math.max(authored, peak / maxDps));
  }
  return out;
}

/** Frames put on an even grid of `fps` a second (recording_timing.py resample_recording): straight lines between the
    frames there are. */
export function resampled(times: number[], frames: Pose[], fps = FPS): Pose[] {
  const duration = times[times.length - 1] - times[0];
  if (!(duration > 0)) return frames.map((frame) => [...frame]);
  // (Python's round, half to even, as HAL counts its poses: a recording of 15.95 s is 478 thirtieths there, not 479)
  const exact = duration * fps, near = Math.round(exact);
  const step = 1 / fps, total = Math.max(1, Math.abs(exact % 1) === 0.5 && near % 2 !== 0 ? near - 1 : near);
  const out: Pose[] = [];
  let src = 0;
  for (let k = 0; k <= total; k += 1) {
    const t = times[0] + Math.min(k * step, duration);
    while (src < times.length - 2 && times[src + 1] < t) src += 1;
    const span = times[src + 1] - times[src];
    const p = span <= 0 ? 0 : Math.min(1, Math.max(0, (t - times[src]) / span));
    out.push(frames[src].map((value, j) => value + (frames[src + 1][j] - value) * p));
  }
  return out;
}

/** A pose as HAL names it, for whoever reads a move: "base_yaw 12, base_pitch 30, ...". */
export const said = (pose: Pose): string => JOINTS.map((joint, i) => `${joint} ${Math.round(pose[i] * 10) / 10}`).join(', ');
